//! Datos del equipo que no cambian (o casi): sistema, CPU, memoria.
use crate::util::{cmd, leer, redondear};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub const VERSION: &str = "2.0-rs";

/// hostname, so, kernel, cpu_modelo, nucleos, virtual, agente.
pub fn info_fija(raiz: &Path) -> Map<String, Value> {
    let os_rel = leer(&raiz.join("etc/os-release"), "");
    let so = os_rel
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".into());
    let cpuinfo = leer(&raiz.join("proc/cpuinfo"), "");
    let cpu_modelo = cpuinfo
        .lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();
    let nucleos = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) }.max(1);
    let virtual_ = cmd(&["systemd-detect-virt"], 60).trim().to_string();
    let mut m = Map::new();
    m.insert("hostname".into(), json!(hostname()));
    m.insert("so".into(), json!(so));
    m.insert("kernel".into(), json!(leer(Path::new("/proc/sys/kernel/osrelease"), "")));
    m.insert("cpu_modelo".into(), json!(cpu_modelo));
    m.insert("nucleos".into(), json!(nucleos));
    m.insert("virtual".into(), json!(if virtual_.is_empty() { "none".to_string() } else { virtual_ }));
    m.insert("agente".into(), json!(VERSION));
    m
}

/// Memoria en bytes a partir del texto de /proc/meminfo.
pub fn memoria(meminfo: &str) -> Value {
    let valor = |clave: &str| -> u64 {
        meminfo
            .lines()
            .find_map(|l| l.split_once(':').filter(|(k, _)| *k == clave))
            .and_then(|(_, v)| v.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let (total, disp) = (valor("MemTotal"), valor("MemAvailable"));
    let (swap, swap_libre) = (valor("SwapTotal"), valor("SwapFree"));
    json!({"total": total, "usada": total.saturating_sub(disp),
           "swap_total": swap, "swap_usada": swap.saturating_sub(swap_libre)})
}

/// Nombre del equipo (gethostname), como socket.gethostname() en Python.
pub fn hostname() -> String {
    let mut b = [0u8; 256];
    if unsafe { libc::gethostname(b.as_mut_ptr().cast(), b.len()) } != 0 {
        return String::new();
    }
    let fin = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..fin]).into_owned()
}

/// Uso de CPU entre dos lecturas de /proc/stat.
pub struct Cpu {
    ruta: PathBuf,
    prev: (u64, u64, u64),
}

impl Cpu {
    pub fn nuevo(raiz: &Path) -> Cpu {
        let ruta = raiz.join("proc/stat");
        let prev = Cpu::campos(&leer(&ruta, ""));
        Cpu { ruta, prev }
    }

    /// (total, inactivo = idle+iowait, iowait) de la primera línea de /proc/stat.
    pub fn campos(stat: &str) -> (u64, u64, u64) {
        let c: Vec<u64> = stat
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .skip(1)
            .filter_map(|x| x.parse().ok())
            .collect();
        if c.len() < 8 {
            return (0, 0, 0);
        }
        (c[..8].iter().sum(), c[3] + c[4], c[4])
    }

    /// (uso %, iowait %) entre dos lecturas, redondeados a 1 decimal; (0, 0) si no avanzó.
    pub fn de_campos(prev: (u64, u64, u64), act: (u64, u64, u64)) -> (f64, f64) {
        if act.0 <= prev.0 {
            return (0.0, 0.0);
        }
        let dt = (act.0 - prev.0) as f64;
        let di = act.1.saturating_sub(prev.1) as f64;
        let dio = act.2.saturating_sub(prev.2) as f64;
        (redondear(100.0 * (dt - di) / dt, 1), redondear(100.0 * dio / dt, 1))
    }

    pub fn uso(&mut self) -> (f64, f64) {
        let act = Cpu::campos(&leer(&self.ruta, ""));
        let r = Cpu::de_campos(self.prev, act);
        self.prev = act;
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAIZ: &str = "tests/fixtures/raiz1";

    #[test]
    fn memoria_en_bytes() {
        let m = memoria(&leer(&Path::new(RAIZ).join("proc/meminfo"), ""));
        assert_eq!(m, json!({"total": 1024000, "usada": 614400, "swap_total": 204800, "swap_usada": 153600}));
    }

    #[test]
    fn campos_de_stat() {
        // user nice system idle iowait irq softirq steal → total de los 8 primeros
        assert_eq!(Cpu::campos("cpu  100 0 100 700 100 0 0 0 0 0\n"), (1000, 800, 100));
        assert_eq!(Cpu::campos(""), (0, 0, 0));
    }

    #[test]
    fn uso_entre_lecturas() {
        assert_eq!(Cpu::de_campos((1000, 800, 100), (2000, 1500, 150)), (30.0, 5.0));
        assert_eq!(Cpu::de_campos((1000, 800, 100), (1000, 800, 100)), (0.0, 0.0));
        assert_eq!(Cpu::de_campos((0, 0, 0), (3, 2, 0)), (33.3, 0.0));
    }

    #[test]
    fn info_fija_de_ficheros() {
        let f = info_fija(Path::new(RAIZ));
        assert_eq!(f["so"], "Debian GNU/Linux 13 (trixie)");
        assert_eq!(f["cpu_modelo"], "Intel(R) Xeon(R) CPU E5-2650 v2 @ 2.60GHz");
        assert_eq!(f["agente"], "2.0-rs");
        assert!(f["nucleos"].as_u64().unwrap() >= 1);
        for k in ["hostname", "kernel", "virtual"] {
            assert!(f[k].is_string(), "{k}");
        }
    }
}
