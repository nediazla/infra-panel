//! Clientes del AP UniFi: nombres y registro de qué aparece, se va, vuelve o cambia de IP.

use crate::historia::EventoRed;
use crate::py::{s, verdad};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

pub const UNIFI_URL: &str = "https://192.168.1.132:11443/proxy/network/integration/v1";
pub const UNIFI_AP: &str = "ap-unifi";
pub const FALTAS_DESCONECTADO: i64 = 3; // vueltas de 60 s sin verlo para darlo por desconectado

static SUFIJO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+[0-9a-f]{2}:[0-9a-f]{2}$").unwrap());
static MAC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^([0-9a-f]{2}:){5}[0-9a-f]{2}$").unwrap());
pub static MOVIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)iphone|ipad|galaxy|android|pixel|redmi|xiaomi|huawei|oppo|honor|oneplus|motorola|moto |phone|tab").unwrap()
});

/// UniFi llama a los equipos "Galaxy-Tab-A11 59:06" (o solo la MAC si no sabe): se quita la coletilla.
pub fn nombre_cliente(c: &Value) -> String {
    let n = c.get("name").and_then(Value::as_str).unwrap_or("").trim();
    let n = SUFIJO.replace(n, "");
    if MAC.is_match(&n) { String::new() } else { n.into_owned() }
}

fn texto_o(v: Option<&Value>, defecto: &str) -> String {
    if verdad(v) { v.and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| crate::py::texto(v)) } else { defecto.to_string() }
}

/// Aplica una vuelta de clientes vistos al registro (`dispositivos.json`). Devuelve el registro nuevo y los eventos.
pub fn registrar(cl: &[Value], reg: &Value, ahora: i64) -> (Value, Vec<EventoRed>) {
    let mut reg: Map<String, Value> = reg.as_object().cloned().unwrap_or_default();
    let mut eventos: Vec<EventoRed> = Vec::new();
    let mut vistos: Map<String, Value> = Map::new();
    for c in cl {
        if verdad(c.get("macAddress")) {
            vistos.insert(s(c, "macAddress").to_lowercase(), c.clone());
        }
    }
    let ev = |mac: &str, tipo: &str, nombre: String, detalle: String| (ahora, mac.to_string(), tipo.to_string(), nombre, detalle);
    for (mac, c) in &vistos {
        let nombre = nombre_cliente(c);
        let ip = c.get("ipAddress").cloned().unwrap_or(Value::Null);
        let ip_txt = texto_o(Some(&ip), "");
        let previo = reg.get(mac).filter(|d| d.is_object() && verdad(Some(d))).cloned();
        let mut d = match previo {
            None => {
                eventos.push(ev(mac, "nuevo", nombre.clone(), ip_txt.clone()));
                json!({"nombre": nombre, "ip": ip, "primera": ahora, "online": true, "faltas": 0})
            }
            Some(mut d) => {
                let nombre_d = texto_o(d.get("nombre"), &nombre);
                if !verdad(d.get("online")) {
                    eventos.push(ev(mac, "conectado", nombre_d.clone(), ip_txt.clone()));
                }
                if verdad(Some(&ip)) && verdad(d.get("ip")) && Some(&ip) != d.get("ip") {
                    let antes = texto_o(d.get("ip"), "");
                    eventos.push(ev(mac, "ip", nombre_d, format!("{antes} → {ip_txt}")));
                }
                let ip_nueva = if verdad(Some(&ip)) { ip.clone() } else { d.get("ip").cloned().unwrap_or(Value::Null) };
                d["ip"] = ip_nueva;
                d["online"] = json!(true);
                d["faltas"] = json!(0);
                if !nombre.is_empty() && !verdad(d.get("nombre")) {
                    d["nombre"] = json!(nombre);
                }
                d
            }
        };
        d["ultima"] = json!(ahora);
        reg.insert(mac.clone(), d);
    }
    let macs: Vec<String> = reg.keys().cloned().collect();
    for mac in macs {
        let d = &reg[&mac];
        if vistos.contains_key(&mac) || !verdad(d.get("online")) {
            continue;
        }
        let mut d = d.clone();
        let faltas = d.get("faltas").and_then(Value::as_i64).unwrap_or(0) + 1;
        d["faltas"] = json!(faltas);
        if faltas >= FALTAS_DESCONECTADO {
            d["online"] = json!(false);
            eventos.push(ev(&mac, "desconectado", texto_o(d.get("nombre"), ""), texto_o(d.get("ip"), "")));
        }
        reg.insert(mac, d);
    }
    (Value::Object(reg), eventos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombre_vacio() {
        for c in [json!({}), json!({"name": null}), json!({"name": ""}), json!({"name": "   "})] {
            assert_eq!(nombre_cliente(&c), "");
        }
    }

    #[test]
    fn elimina_sufijo_hexadecimal() {
        for n in ["Galaxy-Tab-A11 59:06", "  Galaxy-Tab-A11 AB:CD  "] {
            assert_eq!(nombre_cliente(&json!({"name": n})), "Galaxy-Tab-A11");
        }
    }

    #[test]
    fn descarta_mac_completa() {
        for n in ["aa:bb:cc:dd:ee:ff", "  AA:BB:CC:DD:EE:FF  "] {
            assert_eq!(nombre_cliente(&json!({"name": n})), "");
        }
    }

    #[test]
    fn conserva_nombre_y_sufijos_no_mac() {
        for n in ["Equipo oficina", "Equipo GG:HH", "Equipo ab:cd extra", "Equipoab:cd"] {
            assert_eq!(nombre_cliente(&json!({"name": format!("  {n}  ")})), n);
        }
    }

    fn cli(mac: &str, ip: &str, nombre: &str) -> Value {
        json!({"macAddress": mac, "ipAddress": ip, "name": nombre})
    }

    #[test]
    fn registro_nuevo_conectado_ip_y_desconectado() {
        let (reg, ev) = registrar(&[cli("AA:00:00:00:00:01", "192.168.1.50", "Movil 59:06")], &json!({}), 100);
        assert_eq!(ev, vec![(100, "aa:00:00:00:00:01".into(), "nuevo".into(), "Movil".into(), "192.168.1.50".into())]);
        assert_eq!(reg["aa:00:00:00:00:01"], json!({"nombre": "Movil", "ip": "192.168.1.50", "primera": 100, "online": true, "faltas": 0, "ultima": 100}));
        // tres vueltas sin verlo: desconectado a la tercera
        let (r1, e1) = registrar(&[], &reg, 160);
        let (r2, e2) = registrar(&[], &r1, 220);
        assert!(e1.is_empty() && e2.is_empty());
        let (r3, e3) = registrar(&[], &r2, 280);
        assert_eq!(e3, vec![(280, "aa:00:00:00:00:01".into(), "desconectado".into(), "Movil".into(), "192.168.1.50".into())]);
        assert_eq!(r3["aa:00:00:00:00:01"]["online"], json!(false));
        // vuelve con otra IP
        let (r4, e4) = registrar(&[cli("aa:00:00:00:00:01", "192.168.1.51", "")], &r3, 340);
        assert_eq!(
            e4,
            vec![
                (340, "aa:00:00:00:00:01".into(), "conectado".into(), "Movil".into(), "192.168.1.51".into()),
                (340, "aa:00:00:00:00:01".into(), "ip".into(), "Movil".into(), "192.168.1.50 → 192.168.1.51".into()),
            ]
        );
        assert_eq!(r4["aa:00:00:00:00:01"], json!({"nombre": "Movil", "ip": "192.168.1.51", "primera": 100, "online": true, "faltas": 0, "ultima": 340}));
    }

    #[test]
    fn entrada_del_registro_que_no_es_objeto_no_aborta() {
        // revisión Codex: `d["ip"] = …` sobre una cadena hacía panic; se trata como equipo nuevo
        let reg = json!({"aa:00:00:00:00:01": "roto", "aa:00:00:00:00:02": [1]});
        let (r, ev) = registrar(&[cli("AA:00:00:00:00:01", "192.168.1.50", "Movil"), cli("AA:00:00:00:00:02", "192.168.1.51", "Tele")], &reg, 100);
        assert_eq!(r["aa:00:00:00:00:01"]["ip"], json!("192.168.1.50"));
        assert_eq!(r["aa:00:00:00:00:02"]["nombre"], json!("Tele"));
        assert_eq!(ev.iter().filter(|e| e.2 == "nuevo").count(), 2);
    }
}
