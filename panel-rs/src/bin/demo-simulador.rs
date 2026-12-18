//! Simulador de agentes para la instancia de DEMOSTRACIÓN del servicio (empresa ficticia «Ejemplo S.L.»).
//! Envía cada 30 s a /api/reporte informes con el mismo formato que el agente real, con valores que varían
//! a lo largo del día. Solo para la demo: nunca se instala en una instalación de cliente ni en casa.
//!
//! Variables: SIM_URL (por defecto http://127.0.0.1:8096), SIM_DATOS (carpeta con agentes.json de la demo),
//! SIM_DEF (definición de equipos, servicio/demo/simulador.json).

use serde_json::{Value, json};
use std::{collections::HashMap, fs, thread, time::Duration};

const GB: f64 = 1_073_741_824.0;

struct Azar(u64);
impl Azar {
    fn sig(&mut self) -> f64 {
        // xorshift64*: suficiente para dar ruido a una demo
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn ruido(&mut self, amp: f64) -> f64 {
        (self.sig() * 2.0 - 1.0) * amp
    }
}

fn ahora() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Carga de oficina: baja de noche, sube de 9 a 14 y de 16 a 19 (hora local aproximada, UTC+1).
fn jornada(t: f64) -> f64 {
    let h = ((t / 3600.0) + 1.0).rem_euclid(24.0);
    if (9.0..14.0).contains(&h) || (16.0..19.0).contains(&h) { 1.0 } else if (8.0..20.0).contains(&h) { 0.6 } else { 0.25 }
}

fn f(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(d)
}

fn informe(id: &str, e: &Value, t: f64, inicio: f64, az: &mut Azar) -> Value {
    let carga = jornada(t);
    let cpu = (f(e, "cpu", 5.0) * (0.4 + carga) + az.ruido(f(e, "cpu", 5.0) * 0.3)).clamp(0.2, 99.0);
    let ram_total = f(e, "ram_gb", 8.0) * GB;
    let ram = (f(e, "ram_pct", 40.0) + 8.0 * carga + az.ruido(2.0)).clamp(5.0, 98.0) / 100.0 * ram_total;
    let horas = (t - inicio) / 3600.0;
    let discos: Vec<Value> = e["discos"].as_array().into_iter().flatten().map(|d| {
        let total = f(d, "gb", 100.0) * GB;
        // los discos crecen un poco con el tiempo, como en la vida real
        let uso = (f(d, "uso", 40.0) + horas * f(d, "crece_h", 0.0)).min(99.0) / 100.0;
        json!({"dispositivo": d["dev"].as_str().unwrap_or("/dev/sda1"), "punto": d["punto"].as_str().unwrap_or("/"), "tipo": "ext4", "total": total as u64, "usado": (total * uso) as u64})
    }).collect();
    let red: Vec<Value> = e["red"].as_array().into_iter().flatten().map(|r| {
        let base = f(r, "kbs", 50.0) * (0.3 + carga);
        json!({"estado": "up", "mac": r["mac"], "nombre": r["nombre"], "velocidad": f(r, "vel", 1000.0) as u64,
               "rx": (base + az.ruido(base * 0.4)).max(0.0) as u64, "tx": (base * 0.6 + az.ruido(base * 0.3)).max(0.0) as u64})
    }).collect();
    let fallidos: Vec<&str> = e["fallidos"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let servicios: Vec<Value> = e["servicios"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|u| {
        let caido = fallidos.contains(&u);
        json!({"unidad": u, "descripcion": u, "activo": if caido { "failed" } else { "active" }, "estado": if caido { "failed" } else { "running" }})
    }).collect();
    let docker: Option<Vec<Value>> = e.get("docker").and_then(Value::as_array).map(|l| l.iter().map(|c| json!({
        "nombre": c["nombre"], "imagen": c["imagen"], "estado": c["estado"].as_str().unwrap_or("running"),
        "detalle": c["detalle"].as_str().map(String::from).unwrap_or_else(|| format!("Up {} hours", (horas as u64).max(1) + 72)),
        "proyecto": c["nombre"], "puertos": c["puertos"]})).collect());
    let proxmox = e.get("proxmox").map(|p| {
        let vms: Vec<Value> = p["vms"].as_array().into_iter().flatten().map(|v| {
            let mt = f(v, "ram_gb", 4.0) * GB;
            json!({"vmid": v["vmid"], "nombre": v["nombre"], "tipo": v["tipo"], "estado": v["estado"].as_str().unwrap_or("running"), "arranque": true, "macs": v["macs"],
                   "vcpus": v["vcpus"], "cpu": (f(v, "cpu", 4.0) * (0.4 + carga) + az.ruido(1.5)).max(0.1),
                   "mem_total": mt as u64, "mem": (mt * (f(v, "ram_pct", 50.0) + az.ruido(3.0)) / 100.0) as u64,
                   "disco_total": (f(v, "disco_gb", 64.0) * GB) as u64, "uptime": (t - inicio + 86400.0 * 23.0) as u64})
        }).collect();
        let alm: Vec<Value> = p["almacenamiento"].as_array().into_iter().flatten().map(|a| json!({
            "nombre": a["nombre"], "tipo": a["tipo"], "estado": "available",
            "total": (f(a, "gb", 1000.0) * GB) as u64, "usado": (f(a, "gb", 1000.0) * GB * f(a, "uso", 50.0) / 100.0) as u64})).collect();
        json!({"version": "pve-manager/9.1.2", "vms": vms, "almacenamiento": alm})
    });
    let a = &e["actualizaciones"];
    json!({
        "hostname": id, "so": e["so"], "kernel": e["kernel"], "nucleos": f(e, "nucleos", 4.0) as u64, "cpu_modelo": e["cpu_modelo"],
        "virtual": e["virtual"].as_str().unwrap_or("none"), "agente": "2.0-rs", "ts": t,
        "uptime": (t - inicio + f(e, "uptime_dias", 30.0) * 86400.0) as u64,
        "cpu": (cpu * 10.0).round() / 10.0, "iowait": (az.sig() * 1.5 * carga * 10.0).round() / 10.0,
        "carga": [(cpu / 25.0 * 100.0).round() / 100.0, (cpu / 30.0 * 100.0).round() / 100.0, (cpu / 35.0 * 100.0).round() / 100.0],
        "memoria": {"total": ram_total as u64, "usada": ram as u64, "swap_total": (2.0 * GB) as u64, "swap_usada": 0},
        "discos": discos, "red": red, "servicios": servicios, "docker": docker, "proxmox": proxmox,
        "temperaturas": if e["virtual"].as_str().unwrap_or("none") == "none" { json!([{"sensor": "coretemp", "c": (f(e, "temp", 38.0) + 14.0 * carga + az.ruido(2.0)).round()}]) } else { json!([]) },
        "ips": e["ip"].as_str().map(|ip| json!([{"ip": ip, "iface": "eth0"}])).unwrap_or(json!([])), "vecinos": [],
        "actualizaciones": {"pendientes": f(a, "pendientes", 0.0) as u64, "seguridad": f(a, "seguridad", 0.0) as u64,
                            "reinicio": a["reinicio"] == true, "revisado": t as u64, "paquetes": a["paquetes"].as_array().cloned().unwrap_or_default()}
    })
}

fn main() {
    let url = std::env::var("SIM_URL").unwrap_or_else(|_| "http://127.0.0.1:8096".into());
    let datos = std::env::var("SIM_DATOS").unwrap_or_else(|_| "/opt/infra-panel-demo/datos".into());
    let def_ruta = std::env::var("SIM_DEF").unwrap_or_else(|_| "/opt/infra-panel-demo/simulador.json".into());
    let def: Value = serde_json::from_str(&fs::read_to_string(&def_ruta).expect("SIM_DEF")).expect("JSON de SIM_DEF");
    let inicio = ahora();
    let mut az = Azar(inicio.to_bits() | 1);
    let agente = ureq::Agent::new_with_defaults();
    eprintln!("simulador de la demo → {url}");
    loop {
        // los tokens se releen en cada vuelta: si se da de alta un equipo nuevo, entra sin reiniciar
        let tokens: HashMap<String, String> = fs::read_to_string(format!("{datos}/agentes.json"))
            .ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let t = ahora();
        for (id, e) in def["equipos"].as_object().into_iter().flatten() {
            let Some(tok) = tokens.get(id) else { continue };
            let rep = informe(id, e, t, inicio, &mut az);
            if let Err(err) = agente.post(format!("{url}/api/reporte")).header("Authorization", format!("Bearer {tok}")).header("Content-Type", "application/json").send(rep.to_string()) {
                eprintln!("{id}: {err}");
            }
        }
        thread::sleep(Duration::from_secs(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn informe_tiene_lo_que_exige_el_panel() {
        let e = json!({"ram_gb": 16, "discos": [{"punto": "/", "gb": 100, "uso": 50}], "red": [{"nombre": "eth0", "mac": "02:00:00:00:00:01"}],
                       "servicios": ["nginx", "ssh"], "fallidos": ["nginx"], "actualizaciones": {"pendientes": 3}});
        let r = informe("srv", &e, 1_800_000_000.0, 1_800_000_000.0, &mut Azar(7));
        assert!(infra_panel_muestra_ok(&r));
        assert_eq!(r["servicios"][0]["activo"], "failed");
        assert_eq!(r["actualizaciones"]["pendientes"], 3);
        assert!(r["cpu"].as_f64().unwrap() > 0.0);
    }

    fn infra_panel_muestra_ok(r: &Value) -> bool {
        r["memoria"]["total"].as_u64().is_some() && r["discos"].as_array().is_some_and(|d| !d.is_empty()) && r["red"].is_array()
    }
}
