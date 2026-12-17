//! MCP (stdio, JSON-RPC por líneas) de SOLO LECTURA sobre el infra-panel.
//! Solo hace GET a las rutas de RUTAS: no hay ninguna herramienta que cambie nada.
//! Los cambios irían en un servicio aparte con lista blanca y registro (idea de rocketmq-mcp-control).
use serde_json::{Value, json};
use std::io::{BufRead, Write};

const PROTO: &str = "2025-06-18";

/// (herramienta, ruta, descripción, parámetros admitidos)
const RUTAS: &[(&str, &str, &str, &[&str])] = &[
    ("infra_resumen", "/api/estado", "EMPIEZA POR AQUÍ. Resumen compacto del homelab: recuento de salud, cada equipo (salud, online, CPU %, RAM %, actualizaciones, alertas), servicios caídos y Wazuh.", &[]),
    ("infra_estado", "/api/estado", "Estado COMPLETO y grande (~240 KB); usa infra_resumen salvo que necesites el detalle. Estado actual de todos los equipos, servicios, VMs y alertas del homelab.", &[]),
    ("infra_red", "/api/red", "Dispositivos vistos en la red Wi-Fi UniFi y su historial de conexiones.", &[]),
    ("infra_servicios_historia", "/api/servicios_historia", "Disponibilidad y últimos cambios de estado de los servicios.", &[]),
    ("infra_panorama", "/api/panorama", "Histórico de todos los equipos (CPU, RAM, ping, tráfico). MUY grande con 24 h (~1 MB): pide horas pequeñas (p. ej. 1).", &["horas"]),
    ("infra_historia", "/api/historia", "Histórico de un equipo. Parámetros host (obligatorio) y horas (por defecto 24).", &["host", "horas"]),
];

fn esquema(params: &[&str]) -> Value {
    let mut props = serde_json::Map::new();
    for p in params {
        let t = if *p == "horas" { "number" } else { "string" };
        props.insert(p.to_string(), json!({"type": t}));
    }
    let req: Vec<&str> = params.iter().copied().filter(|p| *p == "host").collect();
    json!({"type": "object", "properties": props, "required": req})
}

struct Panel { url: String, clave: String, cookie: Option<String>, agente: ureq::Agent }

impl Panel {
    fn login(&mut self) -> Result<(), String> {
        let r = self.agente.post(&format!("{}/api/login", self.url))
            .header("Content-Type", "application/json").send(json!({"clave": self.clave}).to_string()).map_err(|e| format!("login: {e}"))?;
        let c = r.headers().get("set-cookie").and_then(|v| v.to_str().ok()).ok_or("login sin cookie")?;
        self.cookie = Some(c.split(';').next().unwrap_or("").to_string());
        Ok(())
    }
    fn get(&mut self, ruta: &str, q: &[(String, String)]) -> Result<String, String> {
        for intento in 0..2 {
            if self.cookie.is_none() { self.login()?; }
            let mut pet = self.agente.get(&format!("{}{ruta}", self.url))
                .header("Cookie", self.cookie.as_deref().unwrap_or(""));
            for (k, v) in q { pet = pet.query(k, v); }
            match pet.call() {
                Ok(mut r) => return r.body_mut().read_to_string().map_err(|e| e.to_string()),
                Err(ureq::Error::StatusCode(401)) if intento == 0 => self.cookie = None, // sesión caducada: reintenta
                Err(e) => return Err(format!("{ruta}: {e}")),
            }
        }
        Err("sesión rechazada".into())
    }
}

/// Lee `url: … clave: …` de ~/.config/infra-panel-cred.txt (o INFRA_PANEL_URL / INFRA_PANEL_CLAVE).
fn credenciales() -> Result<(String, String), String> {
    if let (Ok(u), Ok(c)) = (std::env::var("INFRA_PANEL_URL"), std::env::var("INFRA_PANEL_CLAVE")) { return Ok((u, c)); }
    let f = format!("{}/.config/infra-panel-cred.txt", std::env::var("HOME").unwrap_or_default());
    let txt = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
    let linea = txt.lines().find(|l| l.starts_with("url:")).ok_or("sin línea url:")?;
    let campo = |k: &str| linea.split_whitespace().skip_while(|w| *w != k).nth(1).map(str::to_string);
    Ok((campo("url:").ok_or("sin url")?, campo("clave:").ok_or("sin clave")?))
}

fn llamar(panel: &mut Panel, nombre: &str, args: &Value) -> Result<String, String> {
    let (_, ruta, _, params) = RUTAS.iter().find(|r| r.0 == nombre).ok_or(format!("herramienta desconocida: {nombre}"))?;
    let mut q = vec![];
    for p in *params {
        match args.get(*p) {
            Some(Value::String(s)) => q.push((p.to_string(), s.clone())),
            Some(Value::Number(n)) => q.push((p.to_string(), n.to_string())),
            _ if *p == "host" => return Err("falta host".into()),
            _ => {}
        }
    }
    let t = panel.get(ruta, &q)?;
    if nombre == "infra_resumen" {
        let v: Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
        return Ok(resumir(&v).to_string());
    }
    Ok(t)
}

/// Reduce /api/estado (~240 KB) a lo que un modelo necesita para opinar (~10 KB).
fn resumir(e: &Value) -> Value {
    let pct = |u: &Value, t: &Value| match (u.as_f64(), t.as_f64()) {
        (Some(u), Some(t)) if t > 0.0 => json!((u / t * 1000.0).round() / 10.0),
        _ => Value::Null,
    };
    let nodos: Vec<Value> = e["nodos"].as_array().into_iter().flatten().map(|n| {
        let r = &n["reporte"];
        let alertas: Vec<String> = n["alertas"].as_array().into_iter().flatten()
            .map(|a| format!("{}: {}", a["nivel"].as_str().unwrap_or(""), a["texto"].as_str().unwrap_or(""))).collect();
        json!({"id": n["id"], "tipo": n["tipo"], "ip": n["ip"], "salud": n["salud"], "online": n["online"],
               "cpu": r["cpu"], "ram": pct(&r["memoria"]["usada"], &r["memoria"]["total"]),
               "actualizaciones": r["actualizaciones"]["pendientes"], "alertas": alertas})
    }).collect();
    let caidos: Vec<Value> = e["servicios"].as_array().into_iter().flatten()
        .flat_map(|g| g["servicios"].as_array().into_iter().flatten())
        .filter(|s| s["estado"]["ok"] == false)
        .map(|s| json!({"id": s["id"], "host": s["host"], "error": s["estado"]["error"], "codigo": s["estado"]["codigo"]})).collect();
    json!({"ts": e["ts"], "resumen": e["resumen"], "nodos": nodos, "servicios_caidos": caidos,
           "wazuh": {"niveles": e["wazuh"]["niveles"], "equipos": e["wazuh"]["equipos"], "reglas": e["wazuh"]["reglas"]}})
}

fn responder(pet: &Value, panel: &mut Panel) -> Option<Value> {
    let id = pet.get("id")?.clone(); // sin id = notificación: no se contesta
    let r = match pet["method"].as_str().unwrap_or("") {
        "initialize" => json!({"protocolVersion": pet["params"]["protocolVersion"].as_str().unwrap_or(PROTO),
            "capabilities": {"tools": {}}, "serverInfo": {"name": "infra-panel", "version": env!("CARGO_PKG_VERSION")}}),
        "ping" => json!({}),
        "tools/list" => json!({"tools": RUTAS.iter().map(|(n, _, d, p)| json!({"name": n, "description": d,
            "inputSchema": esquema(p), "annotations": {"readOnlyHint": true}})).collect::<Vec<_>>()}),
        "tools/call" => {
            let (texto, error) = match llamar(panel, pet["params"]["name"].as_str().unwrap_or(""), &pet["params"]["arguments"]) {
                Ok(t) => (t, false),
                Err(e) => (e, true),
            };
            json!({"content": [{"type": "text", "text": texto}], "isError": error})
        }
        m => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("método no admitido: {m}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": r}))
}

fn main() {
    let (url, clave) = credenciales().unwrap_or_else(|e| { eprintln!("infra-mcp: {e}"); std::process::exit(1) });
    let agente = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(30))).build().into();
    let mut panel = Panel { url: url.trim_end_matches('/').to_string(), clave, cookie: None, agente };
    let mut out = std::io::stdout().lock();
    for linea in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(pet) = serde_json::from_str::<Value>(&linea) else { continue };
        if let Some(r) = responder(&pet, &mut panel) {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn panel() -> Panel { Panel { url: "http://127.0.0.1:9".into(), clave: String::new(), cookie: None, agente: ureq::agent() } }

    #[test]
    fn lista_solo_lectura() {
        let r = responder(&json!({"id": 1, "method": "tools/list"}), &mut panel()).unwrap();
        let t = r["result"]["tools"].as_array().unwrap();
        assert_eq!(t.len(), RUTAS.len());
        assert!(t.iter().all(|x| x["annotations"]["readOnlyHint"] == true));
        assert!(RUTAS.iter().all(|r| !r.1.contains("login") && !r.1.contains("reporte") && !r.1.contains("wazuh")));
    }
    #[test]
    fn resumen_compacto() {
        let e = json!({"ts": 1, "resumen": {"ok": 1}, "nodos": [{"id": "a", "salud": "ok", "online": true,
            "reporte": {"cpu": 5.0, "memoria": {"usada": 1, "total": 4}, "actualizaciones": {"pendientes": 2}},
            "alertas": [{"nivel": "aviso", "texto": "x"}]}, {"id": "b", "reporte": null, "alertas": []}],
            "servicios": [{"servicios": [{"id": "s1", "estado": {"ok": false, "error": "timeout"}}, {"id": "s2", "estado": {"ok": true}}]}]});
        let r = resumir(&e);
        assert_eq!(r["nodos"][0]["ram"], 25.0);
        assert_eq!(r["nodos"][0]["alertas"][0], "aviso: x");
        assert!(r["nodos"][1]["ram"].is_null());
        assert_eq!(r["servicios_caidos"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn notificacion_sin_respuesta_y_metodo_raro() {
        assert!(responder(&json!({"method": "notifications/initialized"}), &mut panel()).is_none());
        assert_eq!(responder(&json!({"id": 2, "method": "x"}), &mut panel()).unwrap()["error"]["code"], -32601);
    }
    #[test]
    fn historia_exige_host_y_desconocida_falla() {
        assert_eq!(llamar(&mut panel(), "infra_historia", &json!({})).unwrap_err(), "falta host");
        assert!(llamar(&mut panel(), "borrar", &json!({})).is_err());
    }
}
