//! Estado compartido entre los bucles y el servidor HTTP (los globales del `.py`).

use crate::ficheros::Datos;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

#[derive(Default)]
pub struct Unifi {
    pub macs: HashSet<String>,
    pub ips: HashSet<String>,
    pub lista: Vec<Value>,
    pub ts: f64,
}

pub struct Global {
    pub datos: Datos,
    /// nombre -> último reporte del agente (orden de llegada, como el dict de Python)
    pub reportes: Mutex<Map<String, Value>>,
    /// id nodo -> {"ok", "ms", "ts"}
    pub pings: Mutex<HashMap<String, Value>>,
    /// id nodo -> datos SNMP (orden de llegada: decide qué switch gana un enlace)
    pub snmp: Mutex<Map<String, Value>>,
    /// id nodo -> datos Redfish de la iLO
    pub ilo: Mutex<HashMap<String, Value>>,
    /// {} | {"ts","hosts"} | {"ts","error"}
    pub scrutiny: Mutex<Value>,
    pub unifi: Mutex<Unifi>,
    /// id servicio -> {"ok","codigo","ms","error","ts"}
    pub serv_estado: Mutex<HashMap<String, Value>>,
    pub web: std::path::PathBuf,
    pub seguridad_url: String,
    pub scrutiny_url: String,
}

/// `lock()` que sobrevive a un hilo que murió con el candado cogido.
pub fn l<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Global {
    pub fn new(dir: &Path, web: &Path, seguridad_url: &str, scrutiny_url: &str) -> Self {
        Global {
            datos: Datos::new(dir),
            reportes: Mutex::new(Map::new()),
            pings: Mutex::new(HashMap::new()),
            snmp: Mutex::new(Map::new()),
            ilo: Mutex::new(HashMap::new()),
            scrutiny: Mutex::new(json!({})),
            unifi: Mutex::new(Unifi::default()),
            serv_estado: Mutex::new(HashMap::new()),
            web: web.to_path_buf(),
            seguridad_url: seguridad_url.to_string(),
            scrutiny_url: scrutiny_url.to_string(),
        }
    }

    /// Carga un estado en memoria fijo (pruebas y comparación con el `.py`).
    #[allow(dead_code)]
    pub fn cargar_fijo(&self, f: &Value) {
        let mapa = |k: &str| f.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
        *l(&self.reportes) = mapa("reportes");
        *l(&self.snmp) = mapa("snmp");
        *l(&self.pings) = mapa("pings").into_iter().collect();
        *l(&self.ilo) = mapa("ilo").into_iter().collect();
        *l(&self.serv_estado) = mapa("serv_estado").into_iter().collect();
        *l(&self.scrutiny) = f.get("scrutiny").cloned().unwrap_or(json!({}));
        if let Some(u) = f.get("unifi") {
            let cadenas = |k: &str| u.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            *l(&self.unifi) = Unifi {
                macs: cadenas("macs"),
                ips: cadenas("ips"),
                lista: u.get("lista").and_then(Value::as_array).cloned().unwrap_or_default(),
                ts: u.get("ts").and_then(Value::as_f64).unwrap_or(0.0),
            };
        }
    }
}
