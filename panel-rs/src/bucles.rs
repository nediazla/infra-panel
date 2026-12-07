//! Bucles en segundo plano (ping, SNMP, iLO, Scrutiny, UniFi, servicios, resumen, persistencia, limpieza)
//! y la vista Red.

use crate::global::{Global, l};
use crate::historia;
use serde_json::{Value, json};

/// Vista Red: todo lo que se ha conectado al AP UniFi y su historial.
pub fn red(g: &Global) -> rusqlite::Result<Value> {
    let reg = g.datos.registro.get();
    let ev = historia::eventos_red(&historia::abrir(&g.datos.dir)?)?;
    let dispositivos: Vec<Value> = reg
        .as_object()
        .into_iter()
        .flatten()
        .map(|(m, d)| {
            let mut d = d.as_object().cloned().unwrap_or_default();
            d.insert("mac".into(), json!(m));
            Value::Object(d)
        })
        .collect();
    let ts = l(&g.unifi).ts;
    // el .py arranca con ts = 0 (entero) hasta la primera lectura
    let ts = if ts == 0.0 { json!(0) } else { json!(ts) };
    Ok(json!({"dispositivos": dispositivos, "ts": ts, "eventos": ev}))
}
