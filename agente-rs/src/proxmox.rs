//! VMs y almacenamiento del nodo Proxmox (si hay pvesh).
use crate::util::{cmd, existe_ejecutable, redondear};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, OnceLock};

/// `{vms, almacenamiento, version}` del nodo `nodo`; None si `recursos` no es JSON.
/// `config_de(tipo, vmid)` devuelve la salida de `qm|pct config <vmid>`.
pub fn parse(recursos: &str, nodo: &str, config_de: impl Fn(&str, u64) -> String, version: &str) -> Option<Value> {
    let recursos: Vec<Value> = serde_json::from_str(recursos).ok()?;
    let (mut vms, mut almacen) = (Vec::new(), Vec::new());
    let num = |v: &Value| v.as_u64().unwrap_or(0);
    for r in recursos.iter().filter(|r| r["node"].as_str() == Some(nodo)) {
        match r["type"].as_str() {
            Some(tipo @ ("qemu" | "lxc")) => {
                let Some(vmid) = r["vmid"].as_u64() else { continue };
                let conf = config_de(tipo, vmid);
                vms.push(json!({"vmid": vmid, "nombre": r["name"], "tipo": tipo, "estado": r["status"],
                    "cpu": redondear(100.0 * r["cpu"].as_f64().unwrap_or(0.0), 1), "vcpus": r["maxcpu"],
                    "mem": num(&r["mem"]), "mem_total": num(&r["maxmem"]), "disco_total": num(&r["maxdisk"]),
                    "uptime": num(&r["uptime"]), "macs": macs(&conf), "arranque": conf.contains("onboot: 1")}));
            }
            Some("storage") => almacen.push(json!({"nombre": r["storage"], "tipo": r["plugintype"], "estado": r["status"],
                "total": num(&r["maxdisk"]), "usado": num(&r["disk"])})),
            _ => {}
        }
    }
    Some(json!({"vms": vms, "almacenamiento": almacen, "version": version}))
}

/// MACs (en minúscula) que aparecen en una config de qm/pct.
pub fn macs(conf: &str) -> Vec<String> {
    // Equivale a la regex ([0-9A-Fa-f]{2}(?::[0-9A-Fa-f]{2}){5}) del .py, buscando de izquierda a derecha.
    let b = conf.as_bytes();
    let es_mac = |i: usize| {
        i + 17 <= b.len() && (0..17).all(|k| if k % 3 == 2 { b[i + k] == b':' } else { b[i + k].is_ascii_hexdigit() })
    };
    let (mut res, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if es_mac(i) {
            res.push(conf[i..i + 17].to_ascii_lowercase());
            i += 17;
        } else {
            i += 1;
        }
    }
    res
}

/// Refresca `destino` con `leer()` cada `cada`, para siempre, en el hilo que la llame.
/// Así la lectura lenta de Proxmox (qm/pct config de cada VM) no retrasa los envíos.
pub fn bucle(destino: Arc<Mutex<Option<Value>>>, leer: impl Fn() -> Option<Value>, cada: std::time::Duration) {
    loop {
        let v = leer();
        if let Ok(mut g) = destino.lock() {
            *g = v;
        }
        std::thread::sleep(cada);
    }
}

/// Config actual de una VM/LXC leída de /etc/pve (sin lanzar qm/pct, que son Perl y lentos):
/// sin las secciones de instantáneas `[nombre]` ni los comentarios `#`. "" si no existe.
pub fn config_pve(raiz: &std::path::Path, nodo: &str, tipo: &str, vmid: u64) -> String {
    let carpeta = if tipo == "qemu" { "qemu-server" } else { "lxc" };
    let ruta = raiz.join("etc/pve/nodes").join(nodo).join(carpeta).join(format!("{vmid}.conf"));
    let texto = std::fs::read_to_string(ruta).unwrap_or_default();
    texto
        .lines()
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn leer() -> Option<Value> {
    if !existe_ejecutable("pvesh") {
        return None;
    }
    static VERSION: OnceLock<String> = OnceLock::new();
    let version = VERSION.get_or_init(|| cmd(&["pveversion"], 60).trim().to_string());
    let recursos = cmd(&["pvesh", "get", "/cluster/resources", "--output-format", "json"], 60);
    let recursos = if recursos.trim().is_empty() { "[]".to_string() } else { recursos };
    let nodo = crate::fijo::hostname();
    parse(&recursos, &nodo, |tipo, id| {
        let c = config_pve(std::path::Path::new("/"), &nodo, tipo, id);
        if !c.is_empty() {
            return c;
        }
        // Sin fichero (caso raro): como antes, con qm/pct.
        cmd(&[if tipo == "qemu" { "qm" } else { "pct" }, "config", &id.to_string()], 60)
    }, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(tipo: &str, id: u64) -> String {
        match (tipo, id) {
            ("qemu", 100) => "net0: virtio=BC:24:11:AA:BB:CC,bridge=vmbr0\nonboot: 1\n".into(),
            ("lxc", 110) => "net0: name=eth0,hwaddr=BC:24:11:8E:53:00,type=veth\n".into(),
            _ => panic!("no debería pedir la config de {tipo} {id}"),
        }
    }

    #[test]
    fn solo_este_nodo() {
        let p = parse(&std::fs::read_to_string("tests/fixtures/pvesh.json").unwrap(), "dl380", conf, "pve-manager/9").unwrap();
        assert_eq!(p["version"], "pve-manager/9");
        let vms = p["vms"].as_array().unwrap();
        assert_eq!(vms.len(), 2);
        assert_eq!(vms[0], json!({"vmid": 100, "nombre": "unifi", "tipo": "qemu", "estado": "running", "cpu": 3.4,
            "vcpus": 4, "mem": 3364569088u64, "mem_total": 4294967296u64, "disco_total": 85899345920u64, "uptime": 1000,
            "macs": ["bc:24:11:aa:bb:cc"], "arranque": true}));
        assert_eq!(vms[1]["arranque"], false);
        assert_eq!(vms[1]["macs"], json!(["bc:24:11:8e:53:00"]));
        assert_eq!(p["almacenamiento"], json!([{"nombre": "local", "tipo": "dir", "estado": "available", "total": 5000, "usado": 1000}]));
    }

    #[test]
    fn bucle_actualiza_sin_bloquear_al_lector() {
        use std::time::{Duration, Instant};
        let compartido = Arc::new(Mutex::new(None));
        let c = compartido.clone();
        std::thread::spawn(move || bucle(c, || { std::thread::sleep(Duration::from_millis(300)); Some(json!({"vms": []})) }, Duration::from_millis(50)));
        // Mientras la lectura lenta está en marcha, el valor se consulta al instante (aún vacío).
        let t = Instant::now();
        assert!(compartido.lock().unwrap().is_none());
        assert!(t.elapsed() < Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(*compartido.lock().unwrap(), Some(json!({"vms": []})));
    }

    #[test]
    fn config_de_fichero_sin_instantaneas() {
        let raiz = std::path::Path::new("tests/fixtures/raiz4");
        let c = config_pve(raiz, "dl380", "lxc", 125);
        assert_eq!(macs(&c), ["bc:24:11:8e:53:00"]);
        assert!(!c.contains("onboot: 1"), "el onboot de la instantánea no cuenta");
        assert_eq!(config_pve(raiz, "dl380", "qemu", 999), "");
    }

    #[test]
    fn recursos_invalidos() {
        assert!(parse("", "x", conf, "").is_none());
        assert!(parse("no json", "x", conf, "").is_none());
        assert_eq!(parse("[]", "x", conf, "v").unwrap()["vms"], json!([]));
    }
}
