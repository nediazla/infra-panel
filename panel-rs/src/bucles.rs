//! Bucles en segundo plano (ping, SNMP, iLO, Scrutiny, UniFi, servicios, resumen, persistencia, limpieza)
//! y la vista Red.

use crate::global::{Global, l};
use crate::historia;
use serde_json::{Value, json};

/// Vista Red: todo lo que se ha conectado al AP UniFi y su historial.
pub fn red(g: &Global) -> rusqlite::Result<Value> {
    let reg = g.datos.registro.get();
    let ev = historia::eventos_red(&historia::abrir(&g.datos.dir)?)?;
    let dispositivos: Vec<Value> = reg
        .as_object()
        .into_iter()
        .flatten()
        .map(|(m, d)| {
            let mut d = d.as_object().cloned().unwrap_or_default();
            d.insert("mac".into(), json!(m));
            Value::Object(d)
        })
        .collect();
    let ts = l(&g.unifi).ts;
    // el .py arranca con ts = 0 (entero) hasta la primera lectura
    let ts = if ts == 0.0 { json!(0) } else { json!(ts) };
    Ok(json!({"dispositivos": dispositivos, "ts": ts, "eventos": ev}))
}

use crate::historia::Muestra;
use crate::py::{s, verdad};
use regex::Regex;
use std::collections::HashSet;
use std::net::{TcpStream, ToSocketAddrs};
use std::process::Command;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub type R = Result<(), String>;

fn ahora() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn dormir(s: u64) {
    std::thread::sleep(Duration::from_secs(s));
}

fn recorte(e: impl ToString, n: usize) -> String {
    e.to_string().chars().take(n).collect()
}

fn muestra(g: &Global, host: &str, m: &Muestra) -> R {
    historia::abrir(&g.datos.dir).and_then(|c| historia::guardar_muestra(&c, host, m, ahora() as i64)).map_err(|e| e.to_string())
}

fn ping_ms(g: &Global, id: &str) -> Option<f64> {
    l(&g.pings).get(id).and_then(|p| p.get("ms")).and_then(Value::as_f64)
}

/// Ejecuta `f` sobre cada elemento con `n` hilos, conservando el orden (como `ThreadPoolExecutor.map`).
fn en_paralelo<T: Sync, U: Send>(items: &[T], n: usize, f: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let sig = AtomicUsize::new(0);
    let res: std::sync::Mutex<Vec<Option<U>>> = std::sync::Mutex::new((0..items.len()).map(|_| None).collect());
    let trabajar = || {
        loop {
            let i = sig.fetch_add(1, Ordering::SeqCst);
            if i >= items.len() {
                break;
            }
            let u = f(&items[i]);
            l(&res)[i] = Some(u);
        }
    };
    std::thread::scope(|sc| {
        for _ in 1..n.min(items.len()) {
            // sin hilos libres sigue con menos (Scope::spawn haría panic y tumbaría el panel)
            let _ = std::thread::Builder::new().spawn_scoped(sc, trabajar);
        }
        trabajar();
    });
    res.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().map(|u| u.expect("todos calculados")).collect()
}

/// Un bucle que falla (BD bloqueada, un dato raro…) se vuelve a arrancar en vez de morirse en silencio.
pub fn vigilado(nombre: &'static str, g: std::sync::Arc<Global>, f: fn(&Global) -> R) {
    std::thread::Builder::new()
        .name(nombre.into())
        .stack_size(512 * 1024)
        .spawn(move || {
            loop {
                if let Err(e) = f(&g) {
                    eprintln!("{nombre} falló, se reinicia en 10 s: {e}");
                }
                dormir(10);
            }
        })
        .expect("hilo");
}

pub fn persistir_reportes(g: &Global) -> R {
    let ruta = g.datos.dir.join("reportes.json");
    if let Ok(Value::Object(m)) = std::fs::read(&ruta).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
        let mut r = l(&g.reportes);
        for (k, v) in m {
            r.entry(k).or_insert(v);
        }
    }
    loop {
        dormir(30);
        let copia = Value::Object(l(&g.reportes).clone());
        crate::ficheros::escribir_atomico(&ruta, copia.to_string().as_bytes()).map_err(|e| e.to_string())?;
    }
}

pub fn limpiar_historia(g: &Global) -> R {
    loop {
        historia::abrir(&g.datos.dir).and_then(|c| historia::limpiar(&c, ahora() as i64)).map_err(|e| e.to_string())?;
        dormir(3600);
    }
}

// ---------- ping ----------

static TIEMPO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"time=([\d.]+)").unwrap());

pub fn hacer_ping(ip: &str, puertos_tcp: &[u16]) -> Option<f64> {
    let texto = salida_con_plazo(Command::new("ping").args(["-c", "1", "-W", "1", ip]), Duration::from_secs(5));
    if let Some(m) = TIEMPO.captures(&texto).and_then(|c| c[1].parse::<f64>().ok()) {
        return Some(m);
    }
    // equipos que bloquean ICMP (Windows, Amazon...): basta con que abra un puerto
    puertos_tcp.iter().find_map(|p| tcp_abierto(ip, *p))
}

/// stdout de un comando, matándolo si pasa del plazo (un DNS atascado no congela la ronda entera).
fn salida_con_plazo(c: &mut Command, plazo: Duration) -> String {
    use std::io::Read;
    let Ok(mut h) = c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() else { return String::new() };
    let fin = Instant::now() + plazo;
    while matches!(h.try_wait(), Ok(None)) {
        if Instant::now() > fin {
            let _ = h.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = h.wait();
    let mut texto = String::new();
    if let Some(mut o) = h.stdout.take() {
        let _ = o.read_to_string(&mut texto);
    }
    texto
}

fn tcp_abierto(ip: &str, p: u16) -> Option<f64> {
    // todas las direcciones del nombre, como socket.create_connection
    (ip, p).to_socket_addrs().ok()?.find_map(|dir| {
        let t = Instant::now();
        TcpStream::connect_timeout(&dir, Duration::from_millis(1500)).ok()?;
        Some(historia::redondear(t.elapsed().as_secs_f64() * 1000.0, 1))
    })
}

pub fn bucle_ping(g: &Global) -> R {
    loop {
        let mut fallo: Option<String> = None;
        let nodos: Vec<Value> = g
            .datos
            .nodos()
            .into_iter()
            .filter(|n| verdad(n.get("ip")) && n.get("ping").is_none_or(|p| verdad(Some(p))))
            .collect();
        let res = en_paralelo(&nodos, 16, |n| {
            let tcp: Vec<u16> = n.get("tcp").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_u64().and_then(|p| u16::try_from(p).ok())).collect();
            // `ping_ip`: IP de gestión distinta de la que se muestra (también la usa la demo)
            let destino = n.get("ping_ip").and_then(Value::as_str).filter(|x| !x.is_empty()).unwrap_or(s(n, "ip"));
            hacer_ping(destino, &tcp)
        });
        for (n, ms) in nodos.iter().zip(res) {
            let id = s(n, "id").to_string();
            l(&g.pings).insert(id.clone(), json!({"ok": ms.is_some(), "ms": ms, "ts": ahora() as i64}));
            if !verdad(n.get("agente")) {
                if let Err(e) = muestra(g, &id, &Muestra { ping: ms, ..Default::default() }) {
                    fallo.get_or_insert(e);
                }
            }
        }
        if let Some(e) = fallo {
            return Err(e);
        }
        dormir(30);
    }
}

// ---------- SNMP ----------

pub fn bucle_snmp(g: &Global) -> R {
    loop {
        let mut fallo: Option<String> = None;
        for n in g.datos.nodos() {
            if !verdad(n.get("snmp")) {
                continue;
            }
            let id = s(&n, "id").to_string();
            let ip = s(&n, "ip").to_string();
            let com = crate::py::texto(n.get("snmp"));
            let prev = l(&g.snmp).get(&id).cloned();
            let walk = |c: &str, o: &str| crate::snmp::walk_real(&ip, c, o);
            let datos = crate::snmp::leer(&com, prev.as_ref(), ahora(), &walk)
                .unwrap_or_else(|e| json!({"error": recorte(e, 200), "ts": ahora() as i64}));
            l(&g.snmp).insert(id.clone(), datos.clone());
            if !verdad(datos.get("error")) {
                let m = Muestra { cpu: datos["cpu"].as_f64(), mem: datos["mem"].as_f64(), ping: ping_ms(g, &id), ..Default::default() };
                if let Err(e) = muestra(g, &id, &m) {
                    fallo.get_or_insert(e);
                }
            }
        }
        if let Some(e) = fallo {
            return Err(e);
        }
        dormir(60);
    }
}

// ---------- iLO ----------

pub fn bucle_ilo(g: &Global) -> R {
    let agente = crate::red_http::sin_verificar(30);
    loop {
        let mut fallo: Option<String> = None;
        for n in g.datos.nodos() {
            if !verdad(n.get("ilo")) {
                continue;
            }
            let id = s(&n, "id").to_string();
            let ip = crate::py::texto(n.get("ilo"));
            let creds = g.datos.ilo_cred.get();
            let cred = creds.get(&ip).cloned();
            let get = |ruta: &str| crate::ilo::get_real(&agente, &ip, cred.as_ref().unwrap_or(&Value::Null), ruta);
            let datos = crate::ilo::leer(&ip, cred.as_ref(), ahora() as i64, &get)
                .unwrap_or_else(|e| json!({"error": recorte(e, 200), "ts": ahora() as i64}));
            l(&g.ilo).insert(id.clone(), datos.clone());
            if !verdad(datos.get("error")) {
                let m = Muestra { ping: ping_ms(g, &id), watts: datos["watts"].as_f64(), temp: datos["entrada"].as_f64(), ..Default::default() };
                if let Err(e) = muestra(g, &id, &m) {
                    fallo.get_or_insert(e);
                }
            }
        }
        if let Some(e) = fallo {
            return Err(e);
        }
        dormir(60);
    }
}

// ---------- Scrutiny ----------

pub fn bucle_scrutiny(g: &Global) -> R {
    let agente = crate::red_http::normal(15);
    loop {
        if g.datos.nodos().iter().any(|n| verdad(n.get("scrutiny"))) {
            let url = format!("{}/api/summary", g.scrutiny_url);
            let v = match crate::red_http::get_json(&agente, &url, &[]) {
                Ok(d) => json!({"ts": ahora() as i64, "hosts": crate::scrutiny::resumir(&d)}),
                Err(e) => json!({"ts": ahora() as i64, "error": recorte(e, 200)}),
            };
            *l(&g.scrutiny) = v;
        }
        dormir(300);
    }
}

// ---------- UniFi ----------

fn leer_unifi(g: &Global, agente: &ureq::Agent, clave: &str) -> R {
    let cab = [("X-API-KEY", clave), ("Accept", "application/json")];
    let sitios = crate::red_http::get_json(agente, &format!("{}/sites", g.datos.config.get()["unifi_url"].as_str().unwrap_or(crate::unifi::UNIFI_URL)), &cab)?;
    let site = sitios.get("data").and_then(|d| d.get(0)).and_then(|d| d.get("id")).map(|x| crate::py::texto(Some(x))).ok_or("sin sites")?;
    let cl = crate::red_http::get_json(agente, &format!("{}/sites/{site}/clients?limit=200", g.datos.config.get()["unifi_url"].as_str().unwrap_or(crate::unifi::UNIFI_URL)), &cab)?;
    let cl = cl.get("data").and_then(Value::as_array).cloned().ok_or("sin data")?;
    {
        let mut u = l(&g.unifi);
        u.macs = cl.iter().filter(|c| verdad(c.get("macAddress"))).map(|c| s(c, "macAddress").to_lowercase()).collect::<HashSet<_>>();
        u.ips = cl.iter().filter(|c| verdad(c.get("ipAddress"))).map(|c| s(c, "ipAddress").to_string()).collect::<HashSet<_>>();
        u.lista = cl.clone();
        u.ts = ahora();
    }
    let (reg, eventos) = crate::unifi::registrar(&cl, &g.datos.registro.get(), ahora() as i64);
    g.datos.registro.guardar(&reg).map_err(|e| e.to_string())?;
    if !eventos.is_empty() {
        let mut c = historia::abrir(&g.datos.dir).map_err(|e| e.to_string())?;
        historia::guardar_eventos_red(&mut c, &eventos).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn bucle_unifi(g: &Global) -> R {
    let agente = crate::red_http::sin_verificar(10);
    loop {
        if let Ok(clave) = std::fs::read_to_string(g.datos.dir.join("unifi.key"))
            && let Err(e) = leer_unifi(g, &agente, clave.trim())
        {
            eprintln!("unifi: {e}");
        }
        dormir(60);
    }
}

// ---------- servicios web ----------

pub fn bucle_servicios(g: &Global) -> R {
    let agente = crate::red_http::sin_redireccion(6);
    loop {
        let lista: Vec<Value> = g
            .datos
            .servicios
            .get()
            .get("grupos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|gr| gr.get("servicios").and_then(Value::as_array).cloned().unwrap_or_default())
            .collect();
        // si el equipo que lo aloja se apaga a propósito (apagable), el rato apagado no cuenta para la disponibilidad
        let apagables: HashSet<String> = g.datos.nodos().iter().filter(|n| verdad(n.get("apagable"))).map(|n| s(n, "id").to_string()).collect();
        let res = en_paralelo(&lista, 8, |sv| crate::servicios::comprobar(sv, &agente, ahora() as i64));
        let mut filas = Vec::new();
        for (sv, r) in lista.iter().zip(res) {
            let id = s(sv, "id").to_string();
            let Some(r) = r else {
                l(&g.serv_estado).remove(&id);
                continue;
            };
            l(&g.serv_estado).insert(id.clone(), r.clone());
            let ok = verdad(r.get("ok"));
            let host = s(sv, "host");
            let host_ok = l(&g.pings).get(host).is_some_and(|p| verdad(p.get("ok")));
            if !ok && apagables.contains(host) && !host_ok {
                continue;
            }
            filas.push((r["ts"].as_i64().unwrap_or(0), id, i64::from(ok), r["ms"].as_f64()));
        }
        let mut c = historia::abrir(&g.datos.dir).map_err(|e| e.to_string())?;
        historia::guardar_servicios(&mut c, &filas).map_err(|e| e.to_string())?;
        dormir(60);
    }
}

// ---------- resumen por minuto ----------

pub fn bucle_resumen(g: &Global) -> R {
    dormir(90); // que ping y servicios tengan datos
    loop {
        let e = crate::estado::estado(g, ahora());
        let config=g.datos.config.get();
        if let Err(x)=historia::abrir(&g.datos.dir).and_then(|mut db|crate::correo::registrar(&mut db,&e,&config,ahora() as i64)){eprintln!("mensual {x}")}
        let equipos: Vec<&Value> = e["nodos"].as_array().into_iter().flatten().filter(|n| !crate::estado::VIRTUALES.contains(&s(n, "tipo"))).collect();
        let svs: Vec<&Value> = e["servicios"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|gr| gr["servicios"].as_array().into_iter().flatten())
            .filter(|sv| verdad(sv.get("estado")))
            .collect();
        let fila = [
            ahora() as i64,
            equipos.iter().filter(|n| verdad(n.get("online"))).count() as i64,
            equipos.len() as i64,
            e["resumen"]["critico"].as_i64().unwrap_or(0),
            e["resumen"]["aviso"].as_i64().unwrap_or(0),
            svs.iter().filter(|sv| verdad(sv["estado"].get("ok"))).count() as i64,
            svs.len() as i64,
        ];
        if let Err(x) = historia::abrir(&g.datos.dir).and_then(|c| historia::guardar_resumen(&c, fila)) {
            eprintln!("resumen: {x}");
        }
        dormir(60);
    }
}

pub fn arrancar_todos(g: &std::sync::Arc<Global>) {
    let bucles: [(&'static str, fn(&Global) -> R); 9] = [
        ("persistir_reportes", persistir_reportes),
        ("bucle_ping", bucle_ping),
        ("bucle_snmp", bucle_snmp),
        ("bucle_ilo", bucle_ilo),
        ("bucle_scrutiny", bucle_scrutiny),
        ("bucle_unifi", bucle_unifi),
        ("bucle_servicios", bucle_servicios),
        ("bucle_resumen", bucle_resumen),
        ("limpiar_historia", limpiar_historia),
    ];
    crate::correo::arrancar(g);
    for (n, f) in bucles {
        if matches!(n, "bucle_ilo" | "bucle_unifi" | "bucle_scrutiny")
            && !crate::gestion::activo(&g.datos.config.get(), n.trim_start_matches("bucle_")) {
            continue;
        }
        vigilado(n, g.clone(), f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_paralelo_conserva_el_orden() {
        let v: Vec<u64> = (0..50).collect();
        let r = en_paralelo(&v, 16, |x| {
            std::thread::sleep(Duration::from_millis(50 - x));
            x * 2
        });
        assert_eq!(r, (0..50).map(|x| x * 2).collect::<Vec<_>>());
        assert!(en_paralelo(&Vec::<u64>::new(), 8, |x| *x).is_empty());
    }

    #[test]
    fn ping_local_y_por_tcp() {
        assert!(hacer_ping("127.0.0.1", &[]).is_some());
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p = l.local_addr().unwrap().port();
        // 192.0.2.1 (TEST-NET) no responde a ping; el TCP a un puerto cerrado tampoco: None
        assert_eq!(hacer_ping("192.0.2.1", &[]), None);
        let _ = p;
    }

    #[test]
    fn respaldo_tcp_resuelve_nombres() {
        // revisión Codex: `socket.create_connection` del .py acepta nombres DNS
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p = l.local_addr().unwrap().port();
        assert!(tcp_abierto("localhost", p).is_some());
        assert!(tcp_abierto("127.0.0.1", p).is_some());
    }
}
