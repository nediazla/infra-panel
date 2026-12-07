//! Scrutiny (SMART de discos): resumen de `/api/summary` y discos de cada nodo.

use serde_json::{Map, Value, json};

/// ISO-8601 (`2026-12-07T10:00:00Z`, con fracción o desfase) a segundos Unix.
/// Sin zona horaria se toma como UTC (Scrutiny siempre manda `Z`).
pub fn iso_a_ts(texto: Option<&str>) -> Option<i64> {
    let t = texto?.trim();
    if !t.is_ascii() {
        return None; // los cortes de abajo son por byte
    }
    let (fecha, hora) = t.split_once(['T', ' '])?;
    let mut fp = fecha.split('-');
    let (y, mo, d): (i64, i64, i64) = (fp.next()?.parse().ok()?, fp.next()?.parse().ok()?, fp.next()?.parse().ok()?);
    if fp.next().is_some() || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    // separar zona: Z, +HH:MM o -HH:MM
    let (reloj, desfase) = if let Some(r) = hora.strip_suffix('Z') {
        (r, 0)
    } else if let Some(p) = hora.rfind(['+', '-']) {
        let (r, z) = hora.split_at(p);
        let signo = if z.starts_with('-') { -1 } else { 1 };
        let (hh, mm) = z[1..].split_once(':').unwrap_or((&z[1..3.min(z.len())], &z[3.min(z.len())..]));
        (r, signo * (hh.parse::<i64>().ok()? * 3600 + mm.parse::<i64>().unwrap_or(0) * 60))
    } else {
        (hora, 0)
    };
    let reloj = reloj.split('.').next()?;
    let mut hp = reloj.split(':');
    let h: i64 = hp.next()?.parse().ok()?;
    let mi: i64 = hp.next()?.parse().ok()?;
    let se: i64 = hp.next().map(|x| x.parse()).transpose().ok()?.unwrap_or(0);
    // días desde 1970 (algoritmo de Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let dias = era * 146_097 + doe - 719_468;
    Some(dias * 86400 + h * 3600 + mi * 60 + se - desfase)
}

fn o<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.get(k).unwrap_or(&Value::Null)
}

/// `valor or defecto` de Python.
fn o_def(v: &Value, defecto: Value) -> Value {
    if crate::py::verdad(Some(v)) { v.clone() } else { defecto }
}

/// `/api/summary` de Scrutiny -> {host_id: [discos]} con solo lo que pinta el panel.
pub fn resumir(datos: &Value) -> Value {
    let mut hosts: Map<String, Value> = Map::new();
    let resumen = o(o(datos, "data"), "summary");
    if let Some(r) = resumen.as_object() {
        for v in r.values() {
            let d = o(v, "device");
            let s = o(v, "smart");
            if crate::py::verdad(d.get("archived")) {
                continue;
            }
            let min_max = |m: bool| {
                o(v, "temp_history")
                    .as_array()
                    .and_then(|a| {
                        let vals: Vec<&Value> = a.iter().filter_map(|t| t.get("temp")).filter(|t| crate::py::verdad(Some(t))).collect();
                        let pick = vals.into_iter().reduce(|x, y| {
                            let (fx, fy) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
                            if (m && fy < fx) || (!m && fy > fx) { y } else { x }
                        });
                        pick.cloned()
                    })
                    .unwrap_or(Value::Null)
            };
            let host = o_def(o(d, "host_id"), json!("")).as_str().unwrap_or("").to_string();
            let disco = json!({
                "nombre": o_def(o(d, "device_name"), json!("")),
                "tipo": o_def(o(d, "device_type"), json!("")),
                "modelo": o_def(o(d, "model_name"), json!("")),
                "serie": o_def(o(d, "serial_number"), json!("")),
                "capacidad": o_def(o(d, "capacity"), json!(0)),
                "estado": o_def(o(d, "device_status"), json!(0)),
                "temp": o(s, "temp").clone(),
                "horas": o(s, "power_on_hours").clone(),
                "lectura": iso_a_ts(o(s, "collector_date").as_str()),
                "temp_min": min_max(true),
                "temp_max": min_max(false),
            });
            hosts.entry(host).or_insert_with(|| json!([])).as_array_mut().unwrap().push(disco);
        }
    }
    for discos in hosts.values_mut() {
        if let Some(a) = discos.as_array_mut() {
            a.sort_by(|x, y| (crate::py::s(x, "nombre"), crate::py::s(x, "tipo")).cmp(&(crate::py::s(y, "nombre"), crate::py::s(y, "tipo"))));
        }
    }
    Value::Object(hosts)
}

/// Discos SMART de un nodo; None si el nodo no usa Scrutiny o aún no hay lectura.
/// `estado` es `{}` (sin lectura), `{"ts","hosts"}` o `{"ts","error"}`.
pub fn de_nodo(nodo: &Value, estado: &Value) -> Option<Value> {
    if !crate::py::verdad(nodo.get("scrutiny")) || !crate::py::verdad(Some(estado)) {
        return None;
    }
    if crate::py::verdad(estado.get("error")) {
        return Some(json!({"ts": estado["ts"], "error": estado["error"]}));
    }
    let host = match nodo.get("scrutiny") {
        Some(Value::String(h)) => h.as_str(),
        _ => crate::py::s(nodo, "id"),
    };
    let discos = estado.get("hosts").and_then(|h| h.get(host)).cloned().unwrap_or(json!([]));
    Some(json!({"ts": estado["ts"], "discos": discos}))
}

#[cfg(test)]
pub fn resumen_ejemplo(estado: i64, temp: i64, fecha: &str, host: &str) -> Value {
    json!({"data": {"summary": {"u1": {
        "device": {"archived": false, "device_name": "sda", "device_type": "cciss,0", "model_name": "Lexar 512GB SSD",
                   "serial_number": "J1", "capacity": 512110190592i64, "device_status": estado, "host_id": host},
        "smart": {"collector_date": fecha, "temp": temp, "power_on_hours": 11446},
        "temp_history": [{"temp": 35}, {"temp": 39}],
    }, "u2": {"device": {"archived": true, "host_id": host}, "smart": {}}}}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumen_ignora_archivados_y_convierte_fecha() {
        let r = resumir(&resumen_ejemplo(0, 37, "1970-01-01T00:16:40Z", "dl380"));
        let d = r["dl380"].as_array().unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!((&d[0]["tipo"], &d[0]["lectura"], &d[0]["temp_min"], &d[0]["temp_max"]), (&json!("cciss,0"), &json!(1000), &json!(35), &json!(39)));
    }

    #[test]
    fn fechas_iso() {
        assert_eq!(iso_a_ts(Some("2026-12-07T10:00:00Z")), Some(1_796_637_600));
        assert_eq!(iso_a_ts(Some("2026-12-07T11:00:00.123456+01:00")), Some(1_796_637_600));
        assert_eq!(iso_a_ts(Some("1970-01-01T00:16:40")), Some(1000));
        assert_eq!(iso_a_ts(Some("basura")), None);
        assert_eq!(iso_a_ts(None), None);
    }

    #[test]
    fn nodo_sin_scrutiny_o_sin_lectura() {
        assert_eq!(de_nodo(&json!({"id": "dl380"}), &json!({"ts": 1, "hosts": {}})), None);
        assert_eq!(de_nodo(&json!({"id": "dl380", "scrutiny": true}), &json!({})), None);
    }

    #[test]
    fn host_id_explicito() {
        let est = json!({"ts": 1000, "hosts": resumir(&resumen_ejemplo(0, 37, "1970-01-01T00:16:40Z", "otro"))});
        let d = de_nodo(&json!({"id": "dl380", "scrutiny": "otro"}), &est).unwrap();
        assert_eq!(d["discos"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn fecha_con_utf8_en_la_zona_no_aborta() {
        // revisión Codex: cortar «+0é» por bytes partía la «é» y tumbaba el servidor
        for t in ["2026-12-07T10:00:00+0é", "2026-12-07T10:00:00+é", "2026-12-07T10:00:00-ñ:00"] {
            assert_eq!(iso_a_ts(Some(t)), None, "{t}");
        }
    }
}
