//! Servidor HTTP (HTTP/1.0, un hilo por conexión, como `ThreadingHTTPServer` + `BaseHTTPRequestHandler`).

use crate::global::{Global, l};
use crate::historia;
use crate::py::verdad;
use crate::reporte::{muestra_de_reporte, validar_gpus};
use crate::gestion::*;
use crate::sesion::{SESION_H, clave_ok, iguales};
use serde_json::{Map, Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

pub const CUERPO_MAX: usize = 5_000_000;
const CABECERAS_MAX: usize = 65_536;
/// Conexiones atendidas a la vez (23 agentes cada 30 s y unas pocas pestañas; el resto se cierra)
const CONEXIONES_MAX: usize = 64;
static ACTIVAS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub struct Peticion {
    pub metodo: String,
    pub ruta: String,
    pub query: String,
    pub cabeceras: Vec<(String, String)>,
    pub cuerpo: Vec<u8>,
    /// Content-Length por encima de CUERPO_MAX (el cuerpo no se lee)
    pub grande: bool,
    pub ip: String,
}

impl Peticion {
    pub fn cabecera(&self, k: &str) -> Option<&str> {
        self.cabeceras.iter().find(|(c, _)| c.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }

    /// Token del agente: `Authorization: Bearer <token>`.
    fn token(&self) -> String {
        let a = self.cabecera("Authorization").unwrap_or("");
        a.strip_prefix("Bearer ").unwrap_or(a).trim().to_string()
    }

    /// Valor de un parámetro de la query (`parse_qs(...)[k][0]`).
    fn param(&self, k: &str) -> Option<String> {
        self.query.split('&').filter_map(|p| p.split_once('=')).find(|(c, v)| decodificar(c) == k && !v.is_empty()).map(|(_, v)| decodificar(v))
    }
}

fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(x) => {
                        out.push(x);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn frase(codigo: u16) -> &'static str {
    match codigo {
        200 => "OK",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

/// Fecha HTTP (RFC 7231) para la cabecera `Date`.
fn fecha_http() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (dias, seg) = (t.div_euclid(86400), t.rem_euclid(86400));
    let semana = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][dias.rem_euclid(7) as usize];
    // civil_from_days (Howard Hinnant)
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let mes = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
    format!("{semana}, {d:02} {mes} {y} {:02}:{:02}:{:02} GMT", seg / 3600, seg % 3600 / 60, seg % 60)
}

fn cabecera_estado(s: &mut dyn Write, codigo: u16) -> std::io::Result<()> {
    write!(s, "HTTP/1.0 {codigo} {}\r\nServer: infra\r\nDate: {}\r\n", frase(codigo), fecha_http())
}

pub fn responder(s: &mut dyn Write, codigo: u16, cuerpo: &[u8], tipo: &str, extra: &[(&str, String)]) -> std::io::Result<()> {
    cabecera_estado(s, codigo)?;
    write!(s, "Content-Type: {tipo}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n", cuerpo.len())?;
    for (k, v) in extra {
        write!(s, "{k}: {v}\r\n")?;
    }
    s.write_all(b"\r\n")?;
    s.write_all(cuerpo)?;
    s.flush()
}

fn json_resp(s: &mut dyn Write, codigo: u16, v: &Value) -> std::io::Result<()> {
    responder(s, codigo, v.to_string().as_bytes(), "application/json", &[])
}

fn tipo_de(nombre: &str) -> &'static str {
    match nombre.rsplit_once('.').map(|(_, e)| e) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

/// Lee la petición. None si la conexión no trae una petición válida.
fn leer_peticion(s: &TcpStream) -> Option<Peticion> {
    let mut r = BufReader::new(s.try_clone().ok()?);
    // cada línea se lee con tope: una línea sin fin no llena la memoria
    let leer_linea = |r: &mut BufReader<TcpStream>, quedan: usize| -> Option<String> {
        let mut b = Vec::new();
        r.by_ref().take(quedan as u64 + 1).read_until(b'\n', &mut b).ok()?;
        (b.len() <= quedan).then(|| String::from_utf8_lossy(&b).into_owned())
    };
    let linea = leer_linea(&mut r, CABECERAS_MAX)?;
    let mut partes = linea.split_whitespace();
    let (metodo, objetivo) = (partes.next()?.to_string(), partes.next()?.to_string());
    let mut cabeceras = Vec::new();
    let mut total = linea.len();
    loop {
        let h = leer_linea(&mut r, CABECERAS_MAX.checked_sub(total)?)?;
        if h.is_empty() {
            break;
        }
        total += h.len();
        let h = h.trim_end_matches(['\r', '\n']);
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            cabeceras.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let n: usize = cabeceras.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Length")).and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    let mut cuerpo = Vec::new();
    let grande = n > CUERPO_MAX;
    if n > 0 && !grande {
        cuerpo.resize(n, 0);
        r.read_exact(&mut cuerpo).ok()?;
    }
    let sin_fragmento = objetivo.split('#').next().unwrap_or("");
    let (ruta, query) = sin_fragmento.split_once('?').unwrap_or((sin_fragmento, ""));
    let ip = s.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    Some(Peticion { metodo, ruta: ruta.to_string(), query: query.to_string(), cabeceras, cuerpo, grande, ip })
}

fn cuerpo_json(p: &Peticion) -> Result<Value, String> {
    if p.grande {
        return Err("demasiado grande".into());
    }
    if p.cuerpo.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&p.cuerpo).map_err(|e| e.to_string())
}

fn ahora() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn agente_de_token(g: &Global, token: &str) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let ag = g.datos.agentes.get();
    ag.as_object()?.iter().find(|(_, t)| t.as_str().is_some_and(|t| iguales(t.as_bytes(), token.as_bytes()))).map(|(n, _)| n.clone())
}

fn token_de(g: &Global, nombre: &str, token: &str) -> bool {
    let ag = g.datos.agentes.get();
    let t = ag.get(nombre).and_then(Value::as_str).unwrap_or("");
    !token.is_empty() && iguales(t.as_bytes(), token.as_bytes())
}

fn secreto(g: &Global) -> String {
    g.datos.config.get().get("secreto").and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn manejar(g: &Global, p: &Peticion, s: &mut TcpStream) -> std::io::Result<()> {
    match p.metodo.as_str() {
        "POST" => post(g, p, s),
        "GET" => get(g, p, s),
        _ => responder(s, 501, b"Unsupported method", "text/html;charset=utf-8", &[]),
    }
}

fn post(g: &Global, p: &Peticion, s: &mut TcpStream) -> std::io::Result<()> {
    match p.ruta.as_str() {
        "/api/reporte" => {
            let Some(nombre) = agente_de_token(g, &p.token()) else { return json_resp(s, 401, &json!({"error": "token"})) };
            let ping_ms = l(&g.pings).get(&nombre).and_then(|x| x.get("ms")).and_then(Value::as_f64);
            let rep = cuerpo_json(p).ok().filter(Value::is_object).filter(|r| validar_gpus(r).is_ok());
            let Some(mut rep) = rep else { return json_resp(s, 400, &json!({"error": "reporte GPU inválido"})) };
            let muestra = match muestra_de_reporte(&rep, ping_ms) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("reporte de {nombre} incompleto: {e}");
                    return json_resp(s, 400, &json!({"error": "reporte GPU inválido"}));
                }
            };
            let t = ahora();
            rep["nombre"] = json!(nombre);
            rep["recibido"] = json!(t);
            rep["ip_origen"] = json!(p.ip);
            l(&g.reportes).insert(nombre.clone(), rep);
            match historia::abrir(&g.datos.dir).and_then(|c| historia::guardar_muestra(&c, &nombre, &muestra, t as i64)) {
                Ok(()) => json_resp(s, 200, &json!({"ok": true})),
                Err(e) => {
                    eprintln!("historia: {e}");
                    json_resp(s, 500, &json!({"error": "historia"}))
                }
            }
        }
        "/api/wazuh" | "/api/wazuh_detalle" => {
            if !activo(&g.datos.config.get(),"wazuh"){return json_resp(s,404,&json!({}))}
            // resumen de alertas (cada 5 min) o detalle por equipo (cada hora) que calcula el propio contenedor wazuh
            if !token_de(g, "wazuh", &p.token()) {
                return json_resp(s, 401, &json!({"error": "token"}));
            }
            let Some(mut datos) = cuerpo_json(p).ok().filter(Value::is_object) else {
                return json_resp(s, 400, &json!({"error": "cuerpo"}));
            };
            datos["recibido"] = json!(ahora() as i64);
            let destino = if p.ruta == "/api/wazuh" { &g.datos.wazuh } else { &g.datos.wazuh_detalle };
            match destino.guardar(&datos) {
                Ok(()) => json_resp(s, 200, &json!({"ok": true})),
                Err(e) => json_resp(s, 500, &json!({"error": e.to_string()})),
            }
        }
        "/api/login" => {
            static INTENTOS:std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<std::net::IpAddr,Vec<f64>>>>=std::sync::LazyLock::new(Default::default);
            let ip=s.peer_addr()?.ip();
            {
                let mut m=l(&INTENTOS);
                m.retain(|_,v|v.last().is_some_and(|t|ahora()-t<300.));
                if !permitir(m.entry(ip).or_default(),ahora()){return json_resp(s,429,&json!({"error":"limite"}))}
            }
            let c = cuerpo_json(p).unwrap_or(Value::Null);
            let clave = c.get("clave").and_then(Value::as_str).unwrap_or("");
            if secreto(g).is_empty() {
                return json_resp(s, 500, &json!({"error": "config"}));
            }
            // scrypt usa 16 MB y ~50 ms: de uno en uno para que no se pueda agotar la memoria con logins en paralelo
            static LOGIN: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let nombre=c["usuario"].as_str().map(str::trim).filter(|x|!x.is_empty()).unwrap_or("admin");
            let config=g.datos.config.get();
            let ok = {
                let _turno = l(&LOGIN);
                usuarios(&config).into_iter().find(|u|u["nombre"]==nombre && clave_ok(u,clave))
            };
            if let Some(u)=ok {
                audit(g,nombre,"login");
                let exp = (ahora() + (SESION_H * 3600) as f64) as i64;
                let cookie = format!("infra_sesion={}; Max-Age={}; Path=/; HttpOnly; SameSite=Strict", cookie(&config,&u,exp), SESION_H * 3600);
                return responder(s, 200, json!({"ok": true}).to_string().as_bytes(), "application/json", &[("Set-Cookie", cookie)]);
            }
            audit(g,nombre,"login fallido");
            json_resp(s, 403, &json!({"error": "clave incorrecta"}))
        }
        "/api/usuarios"|"/api/correo"|"/api/reconocer"|"/api/prueba"=>{
            let Some(u)=identidad(g,p.cabecera("Cookie"),ahora()) else{return json_resp(s,401,&json!({}))};
            let k=&p.ruta[5..];
            if !autorizado(crate::py::s(&u,"rol"),k){return json_resp(s,403,&json!({}))}
            let r=cuerpo_json(p).and_then(|b|cambiar(g,crate::py::s(&u,"nombre"),k,&b));
            match r{Ok(())=>json_resp(s,200,&json!({"ok":true})),Err(e)=>json_resp(s,400,&json!({"error":e}))}
        }
        "/api/logout" => {
            if let Some(u)=identidad(g,p.cabecera("Cookie"),ahora()){audit(g,crate::py::s(&u,"nombre"),"logout");}
            responder(s, 200, json!({"ok": true}).to_string().as_bytes(), "application/json", &[("Set-Cookie", "infra_sesion=; Max-Age=0; Path=/".into())])
        }
        _ => json_resp(s, 404, &json!({"error": "no existe"})),
    }
}

fn get(g: &Global, p: &Peticion, s: &mut TcpStream) -> std::io::Result<()> {
    if p.ruta == "/seguridad" || p.ruta.starts_with("/seguridad/") {
        if !activo(&g.datos.config.get(),"seguridad"){return json_resp(s,404,&json!({}))}
        return crate::proxy::proxy_seguridad(g, p, s);
    }
    if p.ruta == "/api/versiones" {
        // solo para el radar de versiones (LXC agentes): imágenes Docker, Proxmox y apt pendientes
        if !token_de(g, "agentes", &p.token()) {
            return json_resp(s, 401, &json!({"error": "token"}));
        }
        let mut datos = Map::new();
        for (n, r) in l(&g.reportes).iter() {
            let docker: Vec<Value> =
                r.get("docker").and_then(Value::as_array).into_iter().flatten().map(|d| d.get("imagen").cloned().unwrap_or(Value::Null)).collect();
            let proxmox = r.get("proxmox").filter(|x| verdad(Some(x))).and_then(|x| x.get("version")).cloned().unwrap_or(Value::Null);
            datos.insert(
                n.clone(),
                json!({"so": r.get("so"), "recibido": crate::py::f(r.get("recibido")) as i64, "docker": docker,
                       "proxmox": proxmox, "actualizaciones": r.get("actualizaciones")}),
            );
        }
        return json_resp(s, 200, &Value::Object(datos));
    }
    if p.ruta.starts_with("/api/") {
        let Some(u)=identidad(g,p.cabecera("Cookie"),ahora()) else {
            let mut error=json!({"error":"sesion"});
            if g.datos.config.get()["usuarios"].is_array(){error["multiusuario"]=json!(true);}
            return json_resp(s,401,&error);
        };
        let c=g.datos.config.get();
        match p.ruta.as_str(){
            "/api/reconocidas" => match historia::abrir(&g.datos.dir).and_then(|db|crate::correo::reconocidas(&db)){
                Ok(v)=>return json_resp(s,200,&v),Err(_)=>return json_resp(s,500,&json!({}))
            },
            "/api/informe"=>return match historia::abrir(&g.datos.dir).and_then(|db|crate::correo::informe(&db,&p.param("mes").unwrap_or_default(),activo(&c,"wazuh"))){Ok(v)=>json_resp(s,200,&v),Err(_)=>json_resp(s,500,&json!({}))},
            "/api/perfil"=>return json_resp(s,200,&json!({"nombre":u["nombre"],"rol":u["rol"],"modulos":c["modulos"],"marca":c["marca"],"wazuh":c["wazuh_url"].as_str().unwrap_or("https://192.168.1.229:8443"),"scrutiny":g.scrutiny_url,"cliente":c.get("usuarios").is_some()})),
            "/api/ajustes" if u["rol"]=="admin"=>return json_resp(s,200,&ajustes(&c)),
            "/api/ajustes"=>return json_resp(s,403,&json!({})),
            "/api/red" if !activo(&c,"unifi")=>return json_resp(s,404,&json!({})),
            "/api/wazuh_equipo" if !activo(&c,"wazuh")=>return json_resp(s,404,&json!({})),
            _=>()
        }
        let max_h = (24 * historia::RETENCION_DIAS) as f64;
        let horas = || -> Result<f64, ()> {
            let h: f64 = p.param("horas").unwrap_or("24".into()).trim().parse().map_err(|_| ())?;
            if h.is_nan() { Err(()) } else { Ok(h.min(max_h)) }
        };
        let r = match p.ruta.as_str() {
            "/api/estado" => Ok(crate::estado::estado(g, ahora())),
            "/api/red" => crate::bucles::red(g).map_err(|e| e.to_string()),
            "/api/servicios_historia" => {
                historia::abrir(&g.datos.dir).and_then(|c| historia::historia_servicios(&c, ahora() as i64)).map_err(|e| e.to_string())
            }
            "/api/panorama" => match horas() {
                Ok(h) => historia::abrir(&g.datos.dir).and_then(|c| historia::panorama(&c, h, ahora())).map_err(|e| e.to_string()),
                Err(()) => return json_resp(s, 400, &json!({"error": "horas"})),
            },
            "/api/wazuh_equipo" => match p.param("id") {
                // vulnerabilidades y paquetes de UN equipo (el detalle entero pesa cientos de KB)
                Some(id) => {
                    let d = g.datos.wazuh_detalle.get();
                    Ok(json!({"recibido": d.get("recibido"), "equipo": d.get("equipos").and_then(|e| e.get(&id))}))
                }
                None => return json_resp(s, 400, &json!({"error": "parámetros"})),
            },
            "/api/historia" => match (p.param("host"), horas()) {
                (Some(host), Ok(h)) => {
                    historia::abrir(&g.datos.dir).and_then(|c| historia::historia(&c, &host, h, ahora())).map_err(|e| e.to_string())
                }
                _ => return json_resp(s, 400, &json!({"error": "parámetros"})),
            },
            _ => return json_resp(s, 404, &json!({"error": "no existe"})),
        };
        return match r {
            Ok(v) => json_resp(s, 200, &v),
            Err(e) => {
                eprintln!("{}: {e}", p.ruta);
                json_resp(s, 500, &json!({"error": "interno"}))
            }
        };
    }
    // ficheros estáticos: solo el nombre base, dentro de la carpeta web
    let nombre = if p.ruta.is_empty() || p.ruta == "/" { "index.html" } else { p.ruta.rsplit('/').next().unwrap_or("") };
    if nombre=="fondo.webp"{
        let c=g.datos.config.get();
        let file=match c["fondo"].as_str().unwrap_or("casa"){
            "casa"=>"casa.webp",
            "nd2-1"=>"fondo-1.webp","nd2-2"=>"fondo-2.webp","nd2-3"=>"fondo-3.webp","nd2-4"=>"fondo-4.webp",
            _=>return responder(s,204,b"","image/webp",&[])
        };
        if let Ok(b)=std::fs::read(g.web.join("fondos").join(file)){return responder(s,200,&b,"image/webp",&[])}
    }
    if matches!(nombre,"logo.png"|"logo.svg"){
        if g.datos.config.get()["marca"]["logo"]==nombre && std::fs::metadata(g.datos.dir.join(nombre)).is_ok_and(|m|m.is_file() && m.len()<=1048576) && let Ok(b)=std::fs::read(g.datos.dir.join(nombre)) && logo(nombre,&b){
            return responder(s,200,&b,if nombre=="logo.svg"{"image/svg+xml"}else{"image/png"},&[("Content-Security-Policy","default-src 'none'; sandbox".into()),("X-Content-Type-Options","nosniff".into())])
        }
        return responder(s,404,b"","text/plain",&[])
    }
    let ruta = g.web.join(nombre);
    if nombre.is_empty() || nombre == "." || nombre == ".." || !ruta.is_file() {
        return responder(s, 404, b"no existe", "text/plain", &[]);
    }
    match std::fs::read(&ruta) {
        Ok(b) => responder(s, 200, &b, tipo_de(nombre), &[]),
        Err(_) => responder(s, 404, b"no existe", "text/plain", &[]),
    }
}

fn atender(g: Arc<Global>, mut s: TcpStream) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(60)));
    if let Some(p) = leer_peticion(&s) {
        let _ = manejar(&g, &p, &mut s);
    }
    let _ = s.flush();
    let _ = s.shutdown(std::net::Shutdown::Both);
}

/// Atiende conexiones para siempre, un hilo por conexión.
pub fn servir_en(listener: TcpListener, g: Arc<Global>) {
    for c in listener.incoming() {
        match c {
            Ok(s) => {
                use std::sync::atomic::Ordering::SeqCst;
                if ACTIVAS.fetch_add(1, SeqCst) >= CONEXIONES_MAX {
                    ACTIVAS.fetch_sub(1, SeqCst);
                    continue; // se cierra al soltar `s`
                }
                let g = g.clone();
                let lanzado = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
                    atender(g, s);
                    ACTIVAS.fetch_sub(1, SeqCst);
                });
                if lanzado.is_err() {
                    ACTIVAS.fetch_sub(1, SeqCst);
                }
            }
            Err(e) => eprintln!("accept: {e}"),
        }
    }
}
