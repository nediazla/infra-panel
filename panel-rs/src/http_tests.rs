//! Pruebas del servidor HTTP y del proxy de seguridad con un origen falso (como ProxySeguridadTests del `.py`).

use crate::global::Global;
use crate::sesion::firmar;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Entorno {
    _d: tempfile::TempDir,
    puerto: u16,
    g: Arc<Global>,
    suelta: Arc<Mutex<Option<mpsc::Sender<()>>>>,
}

/// Origen falso: responde según la ruta, como el `Origen` de los tests del `.py`.
fn origen() -> (u16, Arc<Mutex<Option<mpsc::Sender<()>>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = l.local_addr().unwrap().port();
    let suelta: Arc<Mutex<Option<mpsc::Sender<()>>>> = Arc::new(Mutex::new(None));
    std::thread::spawn(move || {
        for c in l.incoming() {
            let mut c = c.unwrap();
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut linea = String::new();
                r.read_line(&mut linea).unwrap();
                let ruta = linea.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut secreto = "-".to_string();
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.strip_prefix("X-Panel-Secreto: ") {
                        secreto = v.trim().to_string();
                    }
                }
                let resp = match ruta.as_str() {
                    "/seguridad/ok?x=1" => "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nSet-Cookie: ajena=1\r\nCache-Control: public, max-age=60\r\nContent-Length: 4\r\n\r\nhola".to_string(),
                    "/seguridad/eco" => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{secreto}", secreto.len()),
                    "/seguridad/" => format!("HTTP/1.1 308 Permanent Redirect\r\nLocation: http://127.0.0.1:{puerto}/seguridad\r\nContent-Length: 0\r\n\r\n"),
                    "/seguridad/stream" => {
                        // chunked, como Node: el primer evento sale y el segundo espera a la señal
                        c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n9\r\ndata: 1\n\n\r\n").unwrap();
                        c.flush().unwrap();
                        std::thread::sleep(Duration::from_secs(3));
                        "9\r\ndata: 2\n\n\r\n0\r\n\r\n".to_string()
                    }
                    _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_string(),
                };
                let _ = c.write_all(resp.as_bytes());
            });
        }
    });
    let _ = &suelta;
    (puerto, suelta)
}

fn entorno_con(seguridad_url: Option<String>) -> Entorno {
    let d = tempfile::tempdir().unwrap();
    let datos = d.path().join("datos");
    let web = d.path().join("web");
    std::fs::create_dir_all(&datos).unwrap();
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<h1>panel</h1>").unwrap();
    std::fs::write(web.join("app.js"), "1").unwrap();
    std::fs::write(datos.join("config.json"), json!({"secreto": "prueba"}).to_string()).unwrap();
    std::fs::write(datos.join("redes.json"), r#"[{"id": "lan", "nombre": "LAN", "vlan": null}]"#).unwrap();
    let (po, suelta) = origen();
    let url = seguridad_url.unwrap_or(format!("http://127.0.0.1:{po}"));
    let g = Arc::new(Global::new(&datos, &web, &url, ""));
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = l.local_addr().unwrap().port();
    let g2 = g.clone();
    std::thread::spawn(move || crate::http::servir_en(l, g2));
    Entorno { _d: d, puerto, g, suelta }
}

fn entorno() -> Entorno {
    entorno_con(None)
}

fn cookie() -> String {
    let exp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 3600;
    format!("infra_sesion={}", crate::gestion::cookie(&json!({"secreto":"prueba"}),&json!({"nombre":"admin","rol":"admin"}),exp))
}

struct Resp {
    codigo: u16,
    cab: Vec<(String, String)>,
    cuerpo: Vec<u8>,
}

impl Resp {
    fn h(&self, k: &str) -> Option<&str> {
        self.cab.iter().find(|(c, _)| c.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
}

fn pedir(e: &Entorno, metodo: &str, ruta: &str, cab: &[(&str, &str)], cuerpo: &str) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", e.puerto)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!("{metodo} {ruta} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n", cuerpo.len());
    for (k, v) in cab {
        req += &format!("{k}: {v}\r\n");
    }
    req += "\r\n";
    req += cuerpo;
    s.write_all(req.as_bytes()).unwrap();
    let mut todo = Vec::new();
    s.read_to_end(&mut todo).unwrap();
    let corte = todo.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let cabecera = String::from_utf8_lossy(&todo[..corte]).to_string();
    let mut lineas = cabecera.lines();
    let codigo = lineas.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    let cab = lineas.filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Resp { codigo, cab, cuerpo: todo[corte + 4..].to_vec() }
}

fn con_sesion(e: &Entorno, ruta: &str) -> Resp {
    pedir(e, "GET", ruta, &[("Cookie", &cookie())], "")
}

#[test]
fn sin_sesion_401_y_no_llega_al_origen() {
    let e = entorno();
    assert_eq!(pedir(&e, "GET", "/seguridad/ok?x=1", &[], "").codigo, 401);
}

#[test]
fn con_sesion_pasa_cuerpo_y_cabeceras_seguras() {
    let e = entorno();
    let r = con_sesion(&e, "/seguridad/ok?x=1");
    assert_eq!((r.codigo, r.cuerpo.as_slice()), (200, b"hola".as_slice()));
    assert_eq!(r.h("Content-Type"), Some("text/plain"));
    assert_eq!(r.h("Set-Cookie"), None); // no se filtran cookies del origen
    assert_eq!(r.h("Cache-Control"), Some("private, max-age=60"));
    assert_eq!(r.h("Content-Security-Policy"), Some("frame-ancestors 'self'"));
    assert_eq!(r.h("X-Content-Type-Options"), Some("nosniff"));
}

#[test]
fn secreto_compartido_se_envia_solo_si_existe() {
    let e = entorno();
    assert_eq!(con_sesion(&e, "/seguridad/eco").cuerpo, b"-");
    std::fs::write(e.g.datos.dir.join("seguridad-secreto"), "s3creto\n").unwrap();
    assert_eq!(con_sesion(&e, "/seguridad/eco").cuerpo, b"s3creto");
}

#[test]
fn redireccion_vuelve_a_pasar_por_el_panel() {
    let e = entorno();
    let r = con_sesion(&e, "/seguridad/");
    assert_eq!((r.codigo, r.h("Location")), (308, Some("/seguridad")));
}

#[test]
fn estado_del_origen_se_respeta() {
    let e = entorno();
    assert_eq!(con_sesion(&e, "/seguridad/no-existe").codigo, 404);
}

#[test]
fn origen_caido_da_502() {
    let e = entorno_con(Some("http://127.0.0.1:9".into()));
    assert_eq!(con_sesion(&e, "/seguridad/ok?x=1").codigo, 502);
}

#[test]
fn prefijo_exacto_otras_rutas_no_se_reenvian() {
    let e = entorno();
    assert_eq!(con_sesion(&e, "/seguridadx").codigo, 404);
}

#[test]
fn el_flujo_en_directo_no_se_retiene() {
    let e = entorno();
    let mut s = TcpStream::connect(("127.0.0.1", e.puerto)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    s.write_all(format!("GET /seguridad/stream HTTP/1.1\r\nCookie: {}\r\n\r\n", cookie()).as_bytes()).unwrap();
    let mut r = BufReader::new(s);
    let mut linea = String::new();
    r.read_line(&mut linea).unwrap();
    assert!(linea.starts_with("HTTP/1.0 200"), "{linea}");
    loop {
        let mut h = String::new();
        r.read_line(&mut h).unwrap();
        if h.trim().is_empty() {
            break;
        }
    }
    let mut ev = String::new();
    r.read_line(&mut ev).unwrap(); // llega antes de que el origen termine (que tarda 3 s)
    assert_eq!(ev, "data: 1\n");
    let _ = &e.suelta;
}

#[test]
fn cliente_cierra_sse_no_bloquea() {
    let e = entorno();
    for _ in 0..5 {
        let mut s = TcpStream::connect(("127.0.0.1", e.puerto)).unwrap();
        s.write_all(format!("GET /seguridad/stream HTTP/1.1\r\nCookie: {}\r\n\r\n", cookie()).as_bytes()).unwrap();
        drop(s);
    }
    // con cinco flujos abandonados, el panel sigue contestando al momento
    let t = std::time::Instant::now();
    assert_eq!(pedir(&e, "GET", "/index.html", &[], "").codigo, 200);
    assert!(t.elapsed() < Duration::from_secs(1));
}

#[test]
fn estatico_sin_salir_de_web() {
    let e = entorno();
    let r = pedir(&e, "GET", "/", &[], "");
    assert_eq!((r.codigo, r.h("Content-Type")), (200, Some("text/html; charset=utf-8")));
    assert_eq!(r.cuerpo, b"<h1>panel</h1>");
    assert_eq!(pedir(&e, "GET", "/app.js", &[], "").h("Content-Type"), Some("text/javascript"));
    assert_eq!(pedir(&e, "GET", "/cualquier/cosa/app.js", &[], "").codigo, 200); // basename, como el .py
    for ruta in ["/../datos/config.json", "/..", "/config.json", "/%2e%2e/datos/config.json", "/no-existe.js"] {
        assert_eq!(pedir(&e, "GET", ruta, &[], "").codigo, 404, "{ruta}");
    }
}

#[test]
fn api_estado_incluye_redes_y_exige_sesion() {
    let e = entorno();
    assert_eq!(pedir(&e, "GET", "/api/estado", &[], "").codigo, 401);
    let r = con_sesion(&e, "/api/estado");
    assert_eq!(r.codigo, 200);
    assert_eq!(r.h("Cache-Control"), Some("no-store"));
    let v: serde_json::Value = serde_json::from_slice(&r.cuerpo).unwrap();
    assert_eq!(v["redes"], json!([{"id": "lan", "nombre": "LAN", "vlan": null}]));
}

#[test]
fn reporte_login_y_parametros() {
    let e = entorno();
    std::fs::write(e.g.datos.dir.join("agentes.json"), r#"{"work": "tok-work", "agentes": "tok-radar"}"#).unwrap();
    let rep = json!({"cpu": 5, "memoria": {"usada": 1, "total": 2}, "discos": [], "red": [], "so": "Arch"}).to_string();
    assert_eq!(pedir(&e, "POST", "/api/reporte", &[], &rep).codigo, 401);
    assert_eq!(pedir(&e, "POST", "/api/reporte", &[("Authorization", "Bearer malo")], &rep).codigo, 401);
    assert_eq!(pedir(&e, "POST", "/api/reporte", &[("Authorization", "Bearer tok-work")], "{roto").codigo, 400);
    assert_eq!(pedir(&e, "POST", "/api/reporte", &[("Authorization", "Bearer tok-work")], &rep).codigo, 200);
    let v = pedir(&e, "GET", "/api/versiones", &[("Authorization", "Bearer tok-radar")], "");
    let v: serde_json::Value = serde_json::from_slice(&v.cuerpo).unwrap();
    assert_eq!(v["work"]["so"], json!("Arch"));
    assert_eq!(pedir(&e, "GET", "/api/versiones", &[("Authorization", "Bearer tok-work")], "").codigo, 401);
    let h = con_sesion(&e, "/api/historia?host=work&horas=1");
    let h: serde_json::Value = serde_json::from_slice(&h.cuerpo).unwrap();
    assert_eq!(h[0]["cpu"], json!(5.0));
    assert_eq!(con_sesion(&e, "/api/historia?horas=1").codigo, 400);
    assert_eq!(con_sesion(&e, "/api/panorama?horas=abc").codigo, 400);
    assert_eq!(con_sesion(&e, "/api/no-existe").codigo, 404);
    assert_eq!(pedir(&e, "POST", "/api/otra", &[], "").codigo, 404);
}

#[test]
fn proxy_rechaza_subir_de_carpeta() {
    // revisión Codex: «/seguridad/../x» se reenviaba con el secreto y el origen podía resolverlo fuera de /seguridad
    let e = entorno();
    for r in ["/seguridad/../api/x", "/seguridad/a/%2e%2e/b", "/seguridad/a/%2E%2E/b", "/seguridad/a\\..\\b"] {
        assert_eq!(con_sesion(&e, r).codigo, 400, "{r}");
    }
}

#[test]
fn linea_de_peticion_enorme_se_corta() {
    // revisión Codex: la primera línea se leía entera sin límite
    let e = entorno();
    let mut s = TcpStream::connect(("127.0.0.1", e.puerto)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = s.write_all(format!("GET /{} HTTP/1.1\r\nHost: x\r\n\r\n", "a".repeat(100_000)).as_bytes());
    let mut todo = Vec::new();
    let _ = s.read_to_end(&mut todo);
    assert!(todo.is_empty(), "no debe responder: {}", String::from_utf8_lossy(&todo[..todo.len().min(40)]));
}

#[test]
fn sin_secreto_el_login_falla_y_nadie_entra() {
    let e = entorno();
    std::fs::write(e.g.datos.config.ruta.clone(), json!({"sal": "00", "clave": "x"}).to_string()).unwrap();
    let exp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 3600;
    let c = format!("infra_sesion={}", firmar("", exp));
    assert_eq!(pedir(&e, "GET", "/api/estado", &[("Cookie", &c)], "").codigo, 401);
    assert_eq!(pedir(&e, "GET", "/seguridad/ok", &[("Cookie", &c)], "").codigo, 401);
}

#[test]
fn detalle_de_wazuh_con_token_y_por_equipo_con_sesion() {
    let e = entorno();
    std::fs::write(e.g.datos.dir.join("agentes.json"), r#"{"wazuh": "tk"}"#).unwrap();
    let cuerpo = r#"{"equipos": {"web": {"vulns": [["openssl", "3.0", "CVE-1", "High", 7.5, 2]], "paquetes": [["openssl", "3.0"]]}}}"#;
    assert_eq!(pedir(&e, "POST", "/api/wazuh_detalle", &[("Authorization", "Bearer mal")], cuerpo).codigo, 401);
    assert_eq!(pedir(&e, "POST", "/api/wazuh_detalle", &[("Authorization", "Bearer tk")], cuerpo).codigo, 200);
    // el resumen de 5 min no se pisa con el detalle
    assert!(!e.g.datos.dir.join("wazuh_resumen.json").exists());
    assert_eq!(pedir(&e, "GET", "/api/wazuh_equipo?id=web", &[], "").codigo, 401);
    let r: serde_json::Value = serde_json::from_slice(&con_sesion(&e, "/api/wazuh_equipo?id=web").cuerpo).unwrap();
    assert_eq!(r["equipo"]["vulns"][0][2], "CVE-1");
    assert!(r["recibido"].is_i64());
    let r: serde_json::Value = serde_json::from_slice(&con_sesion(&e, "/api/wazuh_equipo?id=otro").cuerpo).unwrap();
    assert!(r["equipo"].is_null());
    assert_eq!(con_sesion(&e, "/api/wazuh_equipo").codigo, 400);
}

#[test]
fn sesion_legacy_y_roles_de_cliente() {
    let e = entorno();
    let config = json!({"secreto":"prueba","sal":"00","clave":crate::sesion::scrypt_hex("local",&[0])});
    e.g.datos.config.guardar(&config).unwrap();
    let login = pedir(&e, "POST", "/api/login", &[], r#"{"clave":"local"}"#);
    assert_eq!(login.codigo, 200);
    let antigua = login.h("Set-Cookie").unwrap().split(';').next().unwrap();
    assert_eq!(pedir(&e, "GET", "/api/ajustes", &[("Cookie", antigua)], "").codigo, 200);
    let config = json!({"secreto":"prueba","usuarios":[{"nombre":"l","rol":"lector"},{"nombre":"o","rol":"operador"}]});
    e.g.datos.config.guardar(&config).unwrap();
    assert_eq!(pedir(&e, "GET", "/api/ajustes", &[("Cookie", antigua)], "").codigo, 401);
    let db = crate::historia::abrir(&e.g.datos.dir).unwrap();
    db.execute("insert into incidencias(host,inicio) values('pc',0)", []).unwrap();
    for (i, codigo) in [(0,403),(1,200)] {
        let c = format!("infra_sesion={}",crate::gestion::cookie(&config,&config["usuarios"][i],4_000_000_000));
        let h = [("Cookie", c.as_str())];
        assert_eq!(pedir(&e,"POST","/api/usuarios",&h,"{}").codigo,403);
        assert_eq!(pedir(&e,"POST","/api/reconocer",&h,r#"{"host":"pc"}"#).codigo,codigo);
    }
    assert_eq!(crate::correo::reconocidas(&db).unwrap()["pc"],"o");
}
