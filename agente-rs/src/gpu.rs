//! GPUs opcionales: NVIDIA (nvidia-smi) y AMD (sysfs). Un fallo nunca impide el resto del reporte.
use crate::util::{cmd, existe_ejecutable, leer, redondear};
use serde_json::{Value, json};
use std::path::Path;

/// Separa una línea con campos entre comillas dobles (como el módulo csv de Python).
pub fn campos(linea: &str, sep: char, saltar_espacios: bool) -> Vec<String> {
    let mut res = Vec::new();
    let mut actual = String::new();
    let mut comillas = false;
    let mut inicio = true; // al principio de un campo
    let mut cs = linea.chars().peekable();
    while let Some(c) = cs.next() {
        if comillas {
            if c == '"' {
                if cs.peek() == Some(&'"') {
                    actual.push('"');
                    cs.next();
                } else {
                    comillas = false;
                }
            } else {
                actual.push(c);
            }
        } else if c == sep {
            res.push(std::mem::take(&mut actual));
            inicio = true;
        } else if inicio && saltar_espacios && c == ' ' {
            // skipinitialspace
        } else if inicio && c == '"' {
            comillas = true;
            inicio = false;
        } else {
            actual.push(c);
            inicio = false;
        }
    }
    res.push(actual);
    res
}

/// Salida CSV de nvidia-smi → GPUs; None si alguna fila es inválida o no hay filas.
pub fn parse_nvidia(salida: &str) -> Option<Vec<Value>> {
    let mut res = Vec::new();
    for linea in salida.lines().filter(|l| !l.is_empty()) {
        let f = campos(linea, ',', true);
        if f.len() != 7 || f[0].trim().is_empty() {
            return None;
        }
        let mut n = Vec::with_capacity(6);
        for v in &f[1..] {
            let x: f64 = v.trim().parse().ok()?;
            if !x.is_finite() {
                return None;
            }
            n.push(x);
        }
        res.push(json!({"nombre": f[0].trim(), "util": n[0], "vram_usada": n[1], "vram_total": n[2],
                        "temp": n[3], "watts": n[4], "limite_w": n[5]}));
    }
    (!res.is_empty()).then_some(res)
}

fn nvidia() -> Option<Vec<Value>> {
    if !existe_ejecutable("nvidia-smi") {
        return None;
    }
    parse_nvidia(&cmd(&["nvidia-smi",
        "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,power.limit",
        "--format=csv,noheader,nounits"], 5))
}

/// Tarjetas AMD (vendor 0x1002 con gpu_busy_percent) bajo raiz/sys/class/drm/card[0-9]/device.
pub fn amd(raiz: &Path) -> Vec<Value> {
    (0..10).filter_map(|i| una_amd(&raiz.join(format!("sys/class/drm/card{i}/device")))).collect()
}

fn una_amd(d: &Path) -> Option<Value> {
    let num = |ruta: &Path, div: f64| -> Option<f64> { Some(std::fs::read_to_string(ruta).ok()?.trim().parse::<f64>().ok()? / div) };
    if leer(&d.join("vendor"), "") != "0x1002" || !d.join("gpu_busy_percent").exists() {
        return None;
    }
    let mut nombre = "AMD Radeon".to_string();
    let slot = leer(&d.join("uevent"), "").lines().find_map(|l| l.strip_prefix("PCI_SLOT_NAME=").map(str::to_string));
    if let Some(slot) = slot.filter(|s| !s.is_empty()) {
        if existe_ejecutable("lspci") {
            let f = campos(cmd(&["lspci", "-mm", "-s", &slot], 60).trim(), ' ', false);
            if let Some(n) = f.get(3) {
                nombre = n.clone();
            }
        }
    }
    let mut hws: Vec<_> = std::fs::read_dir(d.join("hwmon")).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    hws.sort();
    let (mut temp, mut watts, mut limite) = (0.0, 0.0, 0.0);
    if let Some(hw) = hws.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("hwmon"))) {
        temp = num(&hw.join("temp1_input"), 1000.0)?;
        for f in ["power1_average", "power1_input"] {
            if hw.join(f).exists() {
                watts = num(&hw.join(f), 1e6)?;
                break;
            }
        }
        if hw.join("power1_cap").exists() {
            limite = num(&hw.join("power1_cap"), 1e6)?;
        }
    }
    let g = [num(&d.join("gpu_busy_percent"), 1.0)?,
             redondear(num(&d.join("mem_info_vram_used"), 1048576.0)?, 1),
             redondear(num(&d.join("mem_info_vram_total"), 1048576.0)?, 1),
             temp, watts, limite];
    if !g.iter().all(|x| x.is_finite()) {
        return None;
    }
    Some(json!({"nombre": nombre, "util": g[0], "vram_usada": g[1], "vram_total": g[2],
                "temp": g[3], "watts": g[4], "limite_w": g[5]}))
}

/// NVIDIA + AMD; None si no hay ninguna.
pub fn gpus(raiz: &Path) -> Option<Vec<Value>> {
    let mut v = nvidia().unwrap_or_default();
    v.extend(amd(raiz));
    (!v.is_empty()).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_varias_gpu() {
        let s = "NVIDIA RTX 3060, 0, 100, 12288, 45, 25.50, 170\n\"GPU, segunda\", 99, 200, 1000, 70, 80, 100\n";
        let g = parse_nvidia(s).unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0], json!({"nombre": "NVIDIA RTX 3060", "util": 0.0, "vram_usada": 100.0, "vram_total": 12288.0,
                                "temp": 45.0, "watts": 25.5, "limite_w": 170.0}));
        assert_eq!(g[1]["nombre"], "GPU, segunda");
    }

    #[test]
    fn nvidia_filas_malas() {
        assert!(parse_nvidia("GPU, 1, 2\n").is_none());
        assert!(parse_nvidia("GPU, 1, 2, 3, 4, [N/A], 6\n").is_none());
        assert!(parse_nvidia("GPU, nan, 2, 3, 4, 5, 6\n").is_none());
        assert!(parse_nvidia("").is_none());
    }

    #[test]
    fn lspci_mm() {
        let c = campos(r#"03:00.0 "VGA compatible controller" "Advanced Micro Devices, Inc. [AMD/ATI]" "Navi 23 [Radeon RX 6600]" -r00"#, ' ', false);
        assert_eq!(c[3], "Navi 23 [Radeon RX 6600]");
    }

    #[test]
    fn amd_por_sysfs() {
        let g = amd(Path::new("tests/fixtures/raiz3"));
        assert_eq!(g.len(), 1); // card1 es NVIDIA por vendor
        assert_eq!(g[0]["util"], 37.0);
        assert_eq!(g[0]["vram_usada"], 1024.0);
        assert_eq!(g[0]["vram_total"], 8192.0);
        assert_eq!(g[0]["temp"], 61.0);
        assert_eq!(g[0]["watts"], 95.0);
        assert_eq!(g[0]["limite_w"], 180.0);
        assert!(g[0]["nombre"].is_string());
        assert!(amd(Path::new("/no/existe")).is_empty());
    }
}
