//! Actualizaciones pendientes (lento: un hilo aparte cada 30 min).
use crate::util::{cmd, existe_ejecutable};
use serde::Serialize;
use std::sync::{Arc, Mutex};

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Estado {
    pub pendientes: Option<u64>,
    pub seguridad: Option<u64>,
    pub paquetes: Vec<String>,
    pub reinicio: bool,
    pub revisado: u64,
}

/// (paquetes, cuántos son de seguridad) de `apt-get -s dist-upgrade`.
pub fn parse_apt(salida: &str) -> (Vec<String>, u64) {
    let inst: Vec<&str> = salida.lines().filter(|l| l.starts_with("Inst ")).collect();
    let paquetes = inst.iter().filter_map(|l| l.split_whitespace().nth(1)).map(str::to_string).collect();
    let seguridad = inst.iter().filter(|l| l.to_lowercase().contains("security")).count() as u64;
    (paquetes, seguridad)
}

/// Paquetes de `checkupdates` (Arch).
pub fn parse_checkupdates(salida: &str) -> Vec<String> {
    salida.lines().filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect()
}

fn revisar(e: &Arc<Mutex<Estado>>) {
    let mut nuevo = e.lock().map(|g| g.clone()).unwrap_or_default();
    if existe_ejecutable("apt-get") {
        let (p, s) = parse_apt(&cmd(&["apt-get", "-s", "-o", "Debug::NoLocking=1", "dist-upgrade"], 300));
        nuevo.paquetes = p;
        nuevo.seguridad = Some(s);
        nuevo.reinicio = std::path::Path::new("/var/run/reboot-required").exists();
    } else if existe_ejecutable("checkupdates") {
        nuevo.paquetes = parse_checkupdates(&cmd(&["checkupdates"], 300));
        nuevo.seguridad = None;
        let kernel = crate::util::leer(std::path::Path::new("/proc/sys/kernel/osrelease"), "");
        nuevo.reinicio = !std::path::Path::new("/usr/lib/modules").join(kernel).is_dir();
    }
    nuevo.pendientes = Some(nuevo.paquetes.len() as u64);
    nuevo.revisado = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut g) = e.lock() {
        *g = nuevo;
    }
}

/// Revisa al arrancar y luego cada 1800 s, para siempre.
pub fn bucle(e: Arc<Mutex<Estado>>) {
    loop {
        revisar(&e);
        std::thread::sleep(std::time::Duration::from_secs(1800));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_cuenta_inst_y_seguridad() {
        let (p, s) = parse_apt(&std::fs::read_to_string("tests/fixtures/apt.txt").unwrap());
        assert_eq!(p, ["libssl3", "curl"]);
        assert_eq!(s, 1);
    }

    #[test]
    fn checkupdates_paquetes() {
        assert_eq!(parse_checkupdates(&std::fs::read_to_string("tests/fixtures/checkupdates.txt").unwrap()), ["linux", "vim"]);
    }

    #[test]
    fn estado_inicial_con_nulos() {
        assert_eq!(serde_json::to_value(Estado::default()).unwrap(),
            serde_json::json!({"pendientes": null, "seguridad": null, "paquetes": [], "reinicio": false, "revisado": 0}));
    }
}
