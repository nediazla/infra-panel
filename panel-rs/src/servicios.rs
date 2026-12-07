//! Comprobación de servicios web (vista Servicios), como `comprobar_servicio` del `.py`.

use crate::py::verdad;
use serde_json::{Value, json};
use std::time::Instant;

/// Cualquier respuesta HTTP (también 3xx/401/403) = el servicio contesta; 5xx = contesta pero falla.
/// Devuelve None si el servicio no tiene URL que comprobar (servicio local informativo).
pub fn comprobar(sv: &Value, agente: &ureq::Agent, ahora: i64) -> Option<Value> {
    let url = [sv.get("comprobar"), sv.get("url")].into_iter().find(|u| verdad(*u)).flatten()?.as_str()?.to_string();
    let t0 = Instant::now();
    match agente.get(&url).call() {
        Ok(r) => {
            let codigo = r.status().as_u16();
            Some(json!({"ok": codigo < 500, "codigo": codigo, "ms": t0.elapsed().as_millis() as i64, "error": "", "ts": ahora}))
        }
        Err(e) => {
            let t: String = e.to_string().chars().take(80).collect();
            Some(json!({"ok": false, "codigo": null, "ms": null, "error": t, "ts": ahora}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn servidor_falso(respuesta: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/health", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0u8; 2048];
            let n = c.read(&mut b).unwrap();
            c.write_all(respuesta.as_bytes()).unwrap();
            String::from_utf8_lossy(&b[..n]).to_string()
        });
        (url, h)
    }

    #[test]
    fn sin_url_no_intenta_http() {
        let a = crate::red_http::sin_redireccion(1);
        for sv in [json!({"nombre": "IA local", "url": null}), json!({"nombre": "IA local", "url": ""}), json!({"nombre": "IA local"})] {
            assert_eq!(comprobar(&sv, &a, 1), None);
        }
    }

    #[test]
    fn comprobacion_independiente_del_enlace_publico() {
        let (url, h) = servidor_falso("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let a = crate::red_http::sin_redireccion(5);
        let r = comprobar(&json!({"comprobar": url, "url": "http://no-existe.invalid/"}), &a, 7).unwrap();
        assert_eq!((&r["ok"], &r["codigo"], &r["error"], &r["ts"]), (&json!(true), &json!(200), &json!(""), &json!(7)));
        assert!(h.join().unwrap().starts_with("GET /health"));
    }

    #[test]
    fn redireccion_y_5xx() {
        let (url, _h) = servidor_falso("HTTP/1.1 302 Found\r\nLocation: http://no-existe.invalid/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let a = crate::red_http::sin_redireccion(5);
        let r = comprobar(&json!({"url": url}), &a, 1).unwrap();
        assert_eq!((&r["ok"], &r["codigo"]), (&json!(true), &json!(302)));
        let (url, _h) = servidor_falso("HTTP/1.1 503 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let r = comprobar(&json!({"url": url}), &a, 1).unwrap();
        assert_eq!((&r["ok"], &r["codigo"]), (&json!(false), &json!(503)));
    }

    #[test]
    fn caido_da_error() {
        let a = crate::red_http::sin_redireccion(2);
        let r = comprobar(&json!({"url": "http://127.0.0.1:9/"}), &a, 1).unwrap();
        assert_eq!((&r["ok"], &r["codigo"], &r["ms"]), (&json!(false), &Value::Null, &Value::Null));
        assert!(!r["error"].as_str().unwrap().is_empty());
    }
}
