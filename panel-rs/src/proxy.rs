//! `/seguridad/*` → app Next.js del LXC de Wazuh, solo con sesión válida del panel.
//! Solo GET. El cuerpo pasa por trozos según llega, para que el canal en directo (SSE) no se retenga.

use crate::global::Global;
use crate::http::{Peticion, responder};
use crate::sesion::sesion_valida;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const PASA: [&str; 5] = ["content-type", "cache-control", "etag", "last-modified", "location"];

fn secreto_seguridad(g: &Global) -> String {
    std::fs::read_to_string(g.datos.dir.join("seguridad-secreto")).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// (host, puerto) de una URL `http://host:puerto`.
fn destino(url: &str) -> Option<(String, u16)> {
    let resto = url.strip_prefix("http://")?;
    let hostport = resto.split('/').next()?;
    match hostport.rsplit_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)),
        None => Some((hostport.to_string(), 80)),
    }
}

/// Lector del cuerpo del origen: tal cual o decodificando `chunked`.
fn copiar_cuerpo(r: &mut BufReader<TcpStream>, chunked: bool, s: &mut dyn Write) -> std::io::Result<()> {
    let mut buf = vec![0u8; 8192];
    if !chunked {
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            s.write_all(&buf[..n])?;
            s.flush()?;
        }
    }
    loop {
        let mut tam = String::new();
        if r.read_line(&mut tam)? == 0 {
            return Ok(());
        }
        let tam = usize::from_str_radix(tam.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if tam == 0 {
            return Ok(());
        }
        let mut quedan = tam;
        while quedan > 0 {
            let n = r.read(&mut buf[..quedan.min(8192)])?;
            if n == 0 {
                return Ok(());
            }
            s.write_all(&buf[..n])?;
            quedan -= n;
        }
        s.flush()?;
        let mut crlf = String::new();
        r.read_line(&mut crlf)?;
    }
}

pub fn proxy_seguridad(g: &Global, p: &Peticion, s: &mut TcpStream) -> std::io::Result<()> {
    let ahora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let secreto_sesion = g.datos.config.get().get("secreto").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !sesion_valida(&secreto_sesion, p.cabecera("Cookie"), ahora) {
        return responder(s, 401, br#"{"error":"sesion"}"#, "application/json", &[]);
    }
    let baja = p.ruta.to_ascii_lowercase();
    if baja.contains('\\') || ["%2e", "%2f", "%5c"].iter().any(|c| baja.contains(c)) || p.ruta.split('/').any(|x| x == ".." || x == ".") {
        return responder(s, 400, b"ruta no permitida", "text/plain", &[]);
    }
    let caido = |s: &mut TcpStream| responder(s, 502, "El panel de seguridad no responde".as_bytes(), "text/plain; charset=utf-8", &[]);
    let Some((host, puerto)) = destino(&g.seguridad_url) else { return caido(s) };
    let ruta = if p.query.is_empty() { p.ruta.clone() } else { format!("{}?{}", p.ruta, p.query) };
    // 20 s sin datos cubre de sobra el latido de 8 s del canal en directo (como el timeout del socket del .py)
    let conectar = || -> std::io::Result<BufReader<TcpStream>> {
        let dir = (host.as_str(), puerto).to_socket_addrs()?.next().ok_or(std::io::ErrorKind::NotFound)?;
        let mut o = TcpStream::connect_timeout(&dir, Duration::from_secs(20))?;
        o.set_read_timeout(Some(Duration::from_secs(20)))?;
        let mut req = format!(
            "GET {ruta} HTTP/1.1\r\nHost: {host}:{puerto}\r\nAccept: {}\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
            p.cabecera("Accept").unwrap_or("*/*")
        );
        let sec = secreto_seguridad(g);
        if !sec.is_empty() {
            req += &format!("X-Panel-Secreto: {sec}\r\n");
        }
        req += "\r\n";
        o.write_all(req.as_bytes())?;
        Ok(BufReader::new(o))
    };
    let Ok(mut r) = conectar() else { return caido(s) };
    let mut linea = String::new();
    if r.read_line(&mut linea).is_err() {
        return caido(s);
    }
    let Some(codigo) = linea.split_whitespace().nth(1).and_then(|c| c.parse::<u16>().ok()) else { return caido(s) };
    let mut cabeceras = Vec::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) == 0 {
            break;
        }
        let h = h.trim_end_matches(['\r', '\n']);
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            cabeceras.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let chunked = cabeceras.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked"));
    let mut cab = format!("HTTP/1.0 {codigo} {}\r\nServer: infra\r\n", linea.split_whitespace().skip(2).collect::<Vec<_>>().join(" "));
    for (k, v) in &cabeceras {
        let kl = k.to_ascii_lowercase();
        if PASA.contains(&kl.as_str()) {
            let v = match kl.as_str() {
                "cache-control" => v.replace("public", "private"),
                "location" => v.strip_prefix(&g.seguridad_url).unwrap_or(v).to_string(), // que la redirección vuelva a pasar por el panel
                _ => v.clone(),
            };
            cab += &format!("{k}: {v}\r\n");
        }
    }
    // solo este panel puede incrustarlo
    cab += "Content-Security-Policy: frame-ancestors 'self'\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n";
    s.write_all(cab.as_bytes())?;
    s.flush()?;
    // el navegador cerró la pestaña o el origen cortó: se termina sin más
    let _ = copiar_cuerpo(&mut r, chunked, s);
    Ok(())
}
