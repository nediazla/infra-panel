//! iLO de HPE por Redfish (mismos campos que `leer_ilo` del `.py`).

use crate::py::{s, verdad};
use serde_json::{Value, json};

fn o<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.get(k).unwrap_or(&Value::Null)
}

/// `(o.get("Status") or {}).get("Health") or "–"`
fn salud(x: &Value) -> Value {
    let h = o(o(x, "Status"), "Health");
    if verdad(Some(h)) { h.clone() } else { json!("–") }
}

fn estado(x: &Value) -> Value {
    o(o(x, "Status"), "State").clone()
}

fn recortado(v: &Value) -> Value {
    json!(v.as_str().unwrap_or("").trim())
}

/// `get(ruta)` hace el GET autenticado contra la iLO (inyectable para probar sin red).
pub fn leer(ip: &str, cred: Option<&Value>, ahora: i64, get: &dyn Fn(&str) -> Result<Value, String>) -> Result<Value, String> {
    if !verdad(cred) {
        return Ok(json!({"error": format!("sin credenciales para {ip} en ilo.json"), "ts": ahora}));
    }
    let sis = get("/redfish/v1/Systems/1/")?;
    let pot = get("/redfish/v1/Chassis/1/Power/")?;
    let ter = get("/redfish/v1/Chassis/1/Thermal/")?;
    let man = get("/redfish/v1/Managers/1/")?;
    let lista = |v: &Value, k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let temps: Vec<Value> = lista(&ter, "Temperatures")
        .iter()
        .filter(|t| s(o(t, "Status"), "State") == "Enabled" && verdad(t.get("CurrentReading")))
        .map(|t| {
            let crit = o(t, "UpperThresholdCritical");
            json!({"sensor": o(t, "Name"), "c": o(t, "CurrentReading"),
                   "critico": if verdad(Some(crit)) { crit.clone() } else { Value::Null }, "salud": salud(t)})
        })
        .collect();
    let entrada = temps.iter().find(|t| s(t, "sensor").contains("Inlet")).map(|t| t["c"].clone()).unwrap_or(Value::Null);
    let ps = o(&sis, "ProcessorSummary");
    let fuentes: Vec<Value> = lista(&pot, "PowerSupplies")
        .iter()
        .enumerate()
        .map(|(i, f)| json!({"nombre": format!("Fuente {}", i + 1), "watts": o(f, "PowerCapacityWatts"), "salud": salud(f), "estado": estado(f)}))
        .collect();
    let ventiladores: Vec<Value> = lista(&ter, "Fans")
        .iter()
        .filter(|f| s(o(f, "Status"), "State") == "Enabled")
        .map(|f| json!({"nombre": o(f, "FanName"), "pct": o(f, "CurrentReading"), "salud": salud(f)}))
        .collect();
    Ok(json!({
        "ts": ahora, "modelo": o(&sis, "Model"), "serie": recortado(o(&sis, "SerialNumber")),
        "encendido": o(&sis, "PowerState"), "salud": salud(&sis), "bios": o(&sis, "BiosVersion"),
        "cpu": recortado(o(ps, "Model")), "cpus": o(ps, "Count"),
        "ram_gb": o(o(&sis, "MemorySummary"), "TotalSystemMemoryGiB"),
        "firmware": o(&man, "FirmwareVersion"),
        "licencia": o(o(o(o(&man, "Oem"), "Hp"), "License"), "LicenseString"),
        "watts": o(&pot, "PowerConsumedWatts"),
        "fuentes": fuentes, "ventiladores": ventiladores, "temps": temps, "entrada": entrada,
    }))
}

/// GET real con autenticación básica contra `https://<ip><ruta>` (certificado sin verificar, 30 s).
pub fn get_real(agente: &ureq::Agent, ip: &str, cred: &Value, ruta: &str) -> Result<Value, String> {
    use base64::Engine;
    let par = format!("{}:{}", s(cred, "usuario"), s(cred, "clave"));
    let auth = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(par));
    crate::red_http::get_json(agente, &format!("https://{ip}{ruta}"), &[("Authorization", &auth)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redfish(ruta: &str) -> Result<Value, String> {
        Ok(match ruta {
            "/redfish/v1/Systems/1/" => json!({"Model": "ProLiant DL380 Gen9", "SerialNumber": " CZ123 ", "PowerState": "On",
                "Status": {"Health": "OK", "State": "Enabled"}, "BiosVersion": "P89", "ProcessorSummary": {"Model": " Intel Xeon ", "Count": 2},
                "MemorySummary": {"TotalSystemMemoryGiB": 128}}),
            "/redfish/v1/Chassis/1/Power/" => json!({"PowerConsumedWatts": 180, "PowerSupplies": [
                {"PowerCapacityWatts": 500, "Status": {"Health": "OK", "State": "Enabled"}}, {"PowerCapacityWatts": 500, "Status": {"State": "Absent"}}]}),
            "/redfish/v1/Chassis/1/Thermal/" => json!({"Temperatures": [
                {"Name": "01-Inlet Ambient", "CurrentReading": 21, "UpperThresholdCritical": 42, "Status": {"Health": "OK", "State": "Enabled"}},
                {"Name": "02-CPU 1", "CurrentReading": 40, "UpperThresholdCritical": 0, "Status": {"Health": "OK", "State": "Enabled"}},
                {"Name": "03-Apagado", "CurrentReading": 0, "Status": {"State": "Enabled"}},
                {"Name": "04-Ausente", "CurrentReading": 30, "Status": {"State": "Absent"}}],
                "Fans": [{"FanName": "Fan 1", "CurrentReading": 23, "Status": {"Health": "OK", "State": "Enabled"}}, {"FanName": "Fan 2", "Status": {"State": "Absent"}}]}),
            "/redfish/v1/Managers/1/" => json!({"FirmwareVersion": "2.82", "Oem": {"Hp": {"License": {"LicenseString": "iLO Advanced"}}}}),
            _ => return Err("404".into()),
        })
    }

    #[test]
    fn lectura_completa() {
        let d = leer("192.0.2.5", Some(&json!({"usuario": "u", "clave": "c"})), 1000, &redfish).unwrap();
        assert_eq!(
            d,
            json!({"ts": 1000, "modelo": "ProLiant DL380 Gen9", "serie": "CZ123", "encendido": "On", "salud": "OK", "bios": "P89",
                   "cpu": "Intel Xeon", "cpus": 2, "ram_gb": 128, "firmware": "2.82", "licencia": "iLO Advanced", "watts": 180,
                   "fuentes": [{"nombre": "Fuente 1", "watts": 500, "salud": "OK", "estado": "Enabled"},
                               {"nombre": "Fuente 2", "watts": 500, "salud": "–", "estado": "Absent"}],
                   "ventiladores": [{"nombre": "Fan 1", "pct": 23, "salud": "OK"}],
                   "temps": [{"sensor": "01-Inlet Ambient", "c": 21, "critico": 42, "salud": "OK"},
                             {"sensor": "02-CPU 1", "c": 40, "critico": null, "salud": "OK"}],
                   "entrada": 21})
        );
    }

    #[test]
    fn sin_credenciales() {
        let d = leer("192.0.2.5", None, 1000, &redfish).unwrap();
        assert_eq!(d, json!({"error": "sin credenciales para 192.0.2.5 en ilo.json", "ts": 1000}));
    }
}
