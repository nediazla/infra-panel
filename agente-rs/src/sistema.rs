//! Red, discos, temperaturas e IPs (lo que cambia en cada reporte).
use crate::util::{leer, redondear};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Interfaces que no se cuentan (mismos prefijos que el agente en Python).
pub const IFACES_IGNORADAS: [&str; 11] = ["lo", "veth", "tap", "fwbr", "fwpr", "fwln", "docker", "br-", "virbr", "vnet", "wg"];
const FS_REALES: [&str; 12] = ["ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "vfat", "exfat", "ntfs", "ntfs3", "f2fs", "fuseblk"];

fn ignorada(nombre: &str) -> bool {
    IFACES_IGNORADAS.iter().any(|p| nombre.starts_with(p))
}

/// {interfaz: (rx, tx)} de /proc/net/dev sin las interfaces ignoradas.
pub fn parse_net_dev(texto: &str) -> HashMap<String, (u64, u64)> {
    let mut d = HashMap::new();
    for linea in texto.lines().skip(2) {
        let Some((nombre, resto)) = linea.split_once(':') else { continue };
        let nombre = nombre.trim();
        if ignorada(nombre) {
            continue;
        }
        let v: Vec<u64> = resto.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() > 8 {
            d.insert(nombre.to_string(), (v[0], v[8]));
        }
    }
    d
}

/// Tráfico por interfaz entre dos lecturas.
pub struct Red {
    raiz: PathBuf,
    prev: HashMap<String, (u64, u64)>,
    t: Instant,
}

impl Red {
    pub fn nuevo(raiz: &Path) -> Red {
        let prev = parse_net_dev(&leer(&raiz.join("proc/net/dev"), ""));
        Red { raiz: raiz.to_path_buf(), prev, t: Instant::now() }
    }

    /// [{nombre, rx, tx (bytes/s), estado, velocidad, mac}]
    pub fn tasas(&mut self) -> Vec<Value> {
        let ahora = parse_net_dev(&leer(&self.raiz.join("proc/net/dev"), ""));
        let dt = self.t.elapsed().as_secs_f64().max(1.0);
        // Orden estable por nombre (el .py sigue el orden de /proc/net/dev; al panel le da igual).
        let mut nombres: Vec<&String> = ahora.keys().collect();
        nombres.sort();
        let res = nombres
            .into_iter()
            .map(|nombre| {
                let (rx, tx) = ahora[nombre];
                let (prx, ptx) = self.prev.get(nombre).copied().unwrap_or((rx, tx));
                let dir = self.raiz.join("sys/class/net").join(nombre);
                json!({
                    "nombre": nombre,
                    "rx": (rx.saturating_sub(prx) as f64 / dt) as u64,
                    "tx": (tx.saturating_sub(ptx) as f64 / dt) as u64,
                    "estado": leer(&dir.join("operstate"), "?"),
                    "velocidad": velocidad(&dir),
                    "mac": leer(&dir.join("address"), ""),
                })
            })
            .collect();
        self.prev = ahora;
        self.t = Instant::now();
        res
    }
}

/// Velocidad del enlace como el `.py`: 0 sin portadora o sin dato; el valor (puede ser -1) si la hay.
pub fn velocidad(dir: &Path) -> i64 {
    if leer(&dir.join("carrier"), "") != "1" {
        return 0;
    }
    leer(&dir.join("speed"), "0").parse().unwrap_or(0)
}

/// (dispositivo, punto, tipo) de /proc/mounts que interesan, sin repetir dispositivo.
pub fn filtrar_montajes(mounts: &str) -> Vec<(String, String, String)> {
    let mut vistos = HashSet::new();
    let mut res = Vec::new();
    for linea in mounts.lines() {
        let c: Vec<&str> = linea.split_whitespace().collect();
        if c.len() < 3 {
            continue;
        }
        let (dev, punto, tipo) = (c[0], c[1], c[2]);
        if !FS_REALES.contains(&tipo)
            || vistos.contains(dev)
            || ["/snap", "/var/lib/docker", "/boot/efi"].iter().any(|p| punto.starts_with(p))
        {
            continue;
        }
        vistos.insert(dev.to_string());
        res.push((dev.to_string(), punto.replace("\\040", " "), tipo.to_string()));
    }
    res
}

/// [{punto, dispositivo, tipo, total, usado}] de los sistemas de ficheros reales de 1 GiB o más.
pub fn discos(mounts: &str) -> Vec<Value> {
    let mut res = Vec::new();
    for (dev, punto, tipo) in filtrar_montajes(mounts) {
        let Some((total, libre)) = statvfs(&punto) else { continue };
        if total < 1 << 30 {
            continue;
        }
        res.push(json!({"punto": punto, "dispositivo": dev, "tipo": tipo,
                        "total": total, "usado": total.saturating_sub(libre)}));
    }
    res
}

/// (total, libre para usuarios) en bytes.
fn statvfs(punto: &str) -> Option<(u64, u64)> {
    let c = std::ffi::CString::new(punto).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let f = s.f_frsize as u64;
    Some((s.f_blocks as u64 * f, s.f_bavail as u64 * f))
}

/// [{sensor, c}] con la temperatura máxima de cada hwmon (0 < t < 150).
pub fn temperaturas(raiz: &Path) -> Vec<Value> {
    let base = raiz.join("sys/class/hwmon");
    let Ok(dirs) = std::fs::read_dir(&base) else { return Vec::new() };
    let mut hws: Vec<String> = dirs.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    hws.sort();
    // Se respeta el orden de aparición de cada sensor, como el dict de Python.
    let mut orden: Vec<String> = Vec::new();
    let mut maximo: BTreeMap<String, f64> = BTreeMap::new();
    for hw in hws {
        let dir = base.join(&hw);
        let nombre = leer(&dir.join("name"), &hw);
        let Ok(fich) = std::fs::read_dir(&dir) else { continue };
        for f in fich.flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            if !(n.starts_with("temp") && n.ends_with("_input")) {
                continue;
            }
            let Ok(mili) = leer(&f.path(), "").parse::<f64>() else { continue };
            let t = mili / 1000.0;
            if t > 0.0 && t < 150.0 {
                if !maximo.contains_key(&nombre) {
                    orden.push(nombre.clone());
                }
                let m = maximo.entry(nombre.clone()).or_insert(0.0);
                *m = m.max(t);
            }
        }
    }
    orden.into_iter().map(|k| json!({"sensor": k, "c": redondear(maximo[&k], 1)})).collect()
}

/// [{iface, ip}] de `ip -4 -o addr`, incluidas las wg*.
pub fn parse_ips(salida: &str) -> Vec<Value> {
    salida
        .lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            (p.len() > 3 && (p[1].starts_with("wg") || !ignorada(p[1]))).then(|| json!({"iface": p[1], "ip": p[3]}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAIZ: &str = "tests/fixtures/raiz2";

    #[test]
    fn net_dev_ignora_virtuales() {
        let d = parse_net_dev(&leer(&Path::new(RAIZ).join("proc/net/dev"), ""));
        assert_eq!(d.len(), 1);
        assert_eq!(d["eth0"], (1000, 2000));
    }

    #[test]
    fn tasas_con_datos_de_sys_y_nunca_negativas() {
        let mut r = Red::nuevo(Path::new(RAIZ));
        r.prev.insert("eth0".into(), (5000, 5000)); // contador reiniciado
        let t = r.tasas();
        let eth = t.iter().find(|x| x["nombre"] == "eth0").unwrap();
        assert_eq!(eth["rx"], 0);
        assert_eq!(eth["tx"], 0);
        assert_eq!(eth["estado"], "up");
        assert_eq!(eth["velocidad"], 1000);
        assert_eq!(eth["mac"], "aa:bb:cc:dd:ee:ff");
        assert_eq!(t.len(), 1); // wg0 no cuenta para el tráfico
    }

    #[test]
    fn velocidad_sin_portadora_o_negativa() {
        let tmp = std::env::temp_dir().join(format!("vel-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("speed"), "-1\n").unwrap();
        std::fs::write(tmp.join("carrier"), "1\n").unwrap();
        assert_eq!(velocidad(&tmp), -1);
        std::fs::write(tmp.join("speed"), "\n").unwrap();
        assert_eq!(velocidad(&tmp), 0);
        std::fs::write(tmp.join("speed"), "1000\n").unwrap();
        std::fs::write(tmp.join("carrier"), "0\n").unwrap();
        assert_eq!(velocidad(&tmp), 0);
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn montajes_filtrados() {
        let m = filtrar_montajes(&std::fs::read_to_string("tests/fixtures/mounts").unwrap());
        let puntos: Vec<&str> = m.iter().map(|x| x.1.as_str()).collect();
        assert_eq!(puntos, ["/", "/mnt/mi disco"]);
    }

    #[test]
    fn discos_reales_de_este_equipo() {
        let d = discos("/dev/raiz / ext4 rw 0 0\n");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0]["punto"], "/");
        assert!(d[0]["total"].as_u64().unwrap() >= d[0]["usado"].as_u64().unwrap());
        assert!(discos("/dev/x /no/existe ext4 rw 0 0\n").is_empty());
    }

    #[test]
    fn temperaturas_maximo_por_sensor() {
        let t = temperaturas(Path::new(RAIZ));
        assert_eq!(t, vec![json!({"sensor": "coretemp", "c": 52.5})]);
    }

    #[test]
    fn ips_con_wg_sin_docker() {
        let i = parse_ips(&std::fs::read_to_string("tests/fixtures/ip_addr").unwrap());
        assert_eq!(i, vec![json!({"iface": "eth0", "ip": "192.168.1.10/24"}), json!({"iface": "wg0", "ip": "10.8.0.2/24"})]);
    }
}
