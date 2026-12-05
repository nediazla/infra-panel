mod actualizaciones;
mod fijo;
mod gpu;
mod proxmox;
mod servicios;
mod sistema;
mod util;

use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CONF: &str = "/etc/infra-agente.conf";
const INTERVALO: u64 = 30;

struct Agente {
    nombre: String,
    fija: Map<String, Value>,
    cpu: fijo::Cpu,
    red: sistema::Red,
    pve: Arc<Mutex<Option<Value>>>,
    act: Arc<Mutex<actualizaciones::Estado>>,
}

impl Agente {
    fn nuevo(nombre: Option<String>, act: Arc<Mutex<actualizaciones::Estado>>) -> Agente {
        let raiz = Path::new("/");
        let fija = fijo::info_fija(raiz);
        let nombre = nombre.unwrap_or_else(|| fija["hostname"].as_str().unwrap_or("").to_string());
        Agente { nombre, fija, cpu: fijo::Cpu::nuevo(raiz), red: sistema::Red::nuevo(raiz), pve: Arc::new(Mutex::new(None)), act }
    }

    /// El reporte con las mismas claves que el agente en Python.
    fn reporte(&mut self) -> Value {
        let raiz = Path::new("/");
        let (uso, iowait) = self.cpu.uso();
        let mut carga = [0f64; 3];
        unsafe { libc::getloadavg(carga.as_mut_ptr(), 3) };
        let ahora = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let uptime = util::leer(Path::new("/proc/uptime"), "0").split_whitespace().next()
            .and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) as u64;
        let act = self.act.lock().map(|g| g.clone()).unwrap_or_default();
        let mounts = util::leer(Path::new("/proc/mounts"), "");
        let socket = Path::new("/var/run/docker.sock");
        let mut r = self.fija.clone();
        let mut poner = |k: &str, v: Value| { r.insert(k.into(), v); };
        poner("nombre", json!(self.nombre));
        poner("ts", json!(ahora));
        poner("uptime", json!(uptime));
        poner("cpu", json!(uso));
        poner("iowait", json!(iowait));
        poner("carga", json!(carga.map(|x| util::redondear(x, 2))));
        poner("memoria", fijo::memoria(&util::leer(Path::new("/proc/meminfo"), "")));
        poner("discos", json!(sistema::discos(&mounts)));
        poner("red", json!(self.red.tasas()));
        poner("ips", json!(sistema::parse_ips(&util::cmd(&["ip", "-4", "-o", "addr"], 60))));
        poner("temperaturas", json!(sistema::temperaturas(raiz)));
        poner("servicios", json!(servicios::leer()));
        poner("docker", if socket.exists() { json!(servicios::docker(socket)) } else { Value::Null });
        // Lo refresca un hilo aparte cada 60 s (ver main); aquí solo se copia el último valor.
        poner("proxmox", self.pve.lock().ok().and_then(|g| g.clone()).unwrap_or(Value::Null));
        poner("actualizaciones", json!(act));
        poner("vecinos", Value::Null);
        if let Some(g) = gpu::gpus(raiz) {
            poner("gpus", json!(g));
        }
        Value::Object(r)
    }
}

/// POST del reporte al panel.
fn enviar(url: &str, token: &str, cuerpo: &str) -> Result<(), String> {
    let agente: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into();
    agente
        .post(url)
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .send(cuerpo)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let una_vez = args.iter().any(|a| a == "--una-vez");
    let ruta_conf = args.iter().position(|a| a == "--conf").and_then(|i| args.get(i + 1)).map(String::as_str).unwrap_or(CONF);
    let conf = match std::fs::read_to_string(ruta_conf) {
        Ok(t) => util::leer_conf(&t),
        Err(e) if una_vez => { eprintln!("sin config ({ruta_conf}: {e}); solo se imprime"); Default::default() }
        Err(e) => { eprintln!("no se puede leer {ruta_conf}: {e}"); std::process::exit(1) }
    };
    if conf.contains_key("DESCUBRIR") {
        eprintln!("aviso: DESCUBRIR no está soportado en el agente Rust; se envía vecinos: null");
    }
    let act = Arc::new(Mutex::new(actualizaciones::Estado::default()));
    let mut agente = Agente::nuevo(conf.get("NOMBRE").cloned(), act.clone());
    if una_vez {
        *agente.pve.lock().unwrap() = proxmox::leer();
        std::thread::sleep(Duration::from_secs(2));
        println!("{}", serde_json::to_string_pretty(&agente.reporte()).unwrap_or_default());
        return;
    }
    let (Some(panel), Some(token)) = (conf.get("PANEL"), conf.get("TOKEN")) else {
        eprintln!("faltan PANEL o TOKEN en {ruta_conf}");
        std::process::exit(1)
    };
    let url = format!("{}/api/reporte", panel.trim_end_matches('/'));
    std::thread::spawn(move || actualizaciones::bucle(act));
    // Primera lectura antes de enviar (el primer reporte ya lleva las VMs); luego, cada 60 s en su hilo.
    *agente.pve.lock().unwrap() = proxmox::leer();
    let pve = agente.pve.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        proxmox::bucle(pve, proxmox::leer, Duration::from_secs(60))
    });
    std::thread::sleep(Duration::from_secs(2));
    loop {
        let inicio = Instant::now();
        let cuerpo = agente.reporte().to_string();
        if let Err(e) = enviar(&url, token, &cuerpo) {
            eprintln!("no se pudo enviar: {e}");
        }
        std::thread::sleep(Duration::from_secs(INTERVALO).saturating_sub(inicio.elapsed()).max(Duration::from_secs(1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporte_tiene_las_claves_del_py() {
        let esperadas: Vec<String> = std::fs::read_to_string("tests/fixtures/claves_py.txt").unwrap()
            .lines().filter(|l| *l != "gpus").map(str::to_string).collect();
        let mut a = Agente::nuevo(None, Arc::new(Mutex::new(Default::default())));
        let r = a.reporte();
        let mut claves: Vec<String> = r.as_object().unwrap().keys().filter(|k| *k != "gpus").cloned().collect();
        claves.sort();
        assert_eq!(claves, esperadas);
        assert_eq!(r["agente"], "2.0-rs");
        assert_eq!(r["vecinos"], Value::Null);
        assert_eq!(r["actualizaciones"]["pendientes"], Value::Null);
        assert_eq!(r["carga"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn enviar_a_puerto_cerrado_da_err() {
        assert!(enviar("http://127.0.0.1:9/api/reporte", "x", "{}").is_err());
    }
}
