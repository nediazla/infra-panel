//! SNMP de los Cisco (switch 3650 y router 2901) con `snmpbulkwalk`, igual que el `.py`.

use regex::Regex;
use serde_json::{Map, Value, json};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Resultado de un walk en el orden en que llega (los dict de Python conservan ese orden).
pub type Tabla = Vec<(String, String)>;

fn get<'a>(t: &'a Tabla, k: &str) -> Option<&'a str> {
    t.iter().find(|(c, _)| c == k).map(|(_, v)| v.as_str())
}

pub fn oid(nombre: &str) -> &'static str {
    match nombre {
        "descr" => "1.3.6.1.2.1.1.1.0",
        "uptime" => "1.3.6.1.2.1.1.3.0",
        "nombre" => "1.3.6.1.2.1.1.5.0",
        "ifName" => "1.3.6.1.2.1.31.1.1.1.1",
        "ifAlias" => "1.3.6.1.2.1.31.1.1.1.18",
        "ifOper" => "1.3.6.1.2.1.2.2.1.8",
        "ifAdmin" => "1.3.6.1.2.1.2.2.1.7",
        "ifSpeed" => "1.3.6.1.2.1.31.1.1.1.15",
        "ifIn" => "1.3.6.1.2.1.31.1.1.1.6",
        "ifOut" => "1.3.6.1.2.1.31.1.1.1.10",
        "ifErr" => "1.3.6.1.2.1.2.2.1.14",
        "cpu1" => "1.3.6.1.4.1.9.9.109.1.1.1.1.7",
        "cpu5" => "1.3.6.1.4.1.9.9.109.1.1.1.1.8",
        "memUsada" => "1.3.6.1.4.1.9.9.109.1.1.1.1.12",
        "memLibre" => "1.3.6.1.4.1.9.9.109.1.1.1.1.13",
        "memPoolUsada" => "1.3.6.1.4.1.9.9.48.1.1.1.5",
        "memPoolLibre" => "1.3.6.1.4.1.9.9.48.1.1.1.6",
        "temp" => "1.3.6.1.4.1.9.9.13.1.3.1.3",
        "poeTotal" => "1.3.6.1.2.1.105.1.3.1.1.2",
        "poeUso" => "1.3.6.1.2.1.105.1.3.1.1.4",
        "vlans" => "1.3.6.1.4.1.9.9.46.1.3.1.1.2",
        "fdbPuerto" => "1.3.6.1.2.1.17.4.3.1.2",
        "basePuerto" => "1.3.6.1.2.1.17.1.4.1.2",
        "cdpId" => "1.3.6.1.4.1.9.9.23.1.2.1.1.6",
        "cdpPuerto" => "1.3.6.1.4.1.9.9.23.1.2.1.1.7",
        otro => panic!("OID desconocido {otro}"),
    }
}

/// Salida de `snmpbulkwalk -On -Oq -Ot` a {sufijo: valor}.
pub fn parsear_walk(salida: &str, oid: &str) -> Tabla {
    let mut res: Tabla = Vec::new();
    for linea in salida.lines() {
        if linea.contains(' ') && !linea.contains("No Such") {
            let (k, v) = linea.split_once(' ').unwrap();
            let k = k.trim_start_matches('.');
            let suf = k.get(oid.len() + 1..).unwrap_or("");
            let suf = if suf.is_empty() { "0" } else { suf };
            let v = v.trim().trim_matches('"').to_string();
            match res.iter_mut().find(|(c, _)| c == suf) {
                Some(e) => e.1 = v,
                None => res.push((suf.to_string(), v)),
            }
        }
    }
    res
}

/// Ejecuta `snmpbulkwalk` con un límite de 60 s, como el `subprocess.run(timeout=60)` del `.py`.
pub fn walk_real(ip: &str, comunidad: &str, oid: &str) -> Result<Tabla, String> {
    let mut hijo = Command::new("snmpbulkwalk")
        .args(["-v2c", "-c", comunidad, "-On", "-Oq", "-Ot", "-t", "3", "-r", "1", ip, oid])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("snmpbulkwalk: {e}"))?;
    let mut out = hijo.stdout.take().unwrap();
    let lector = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let inicio = Instant::now();
    loop {
        if hijo.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if inicio.elapsed() > Duration::from_secs(60) {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return Err(format!("Command 'snmpbulkwalk {ip} {oid}' timed out after 60 seconds"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let salida = lector.join().unwrap_or_default();
    Ok(parsear_walk(&salida, oid))
}

fn digitos(x: &str) -> Option<i64> {
    if !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()) { x.parse().ok() } else { None }
}

fn entero(x: Option<&str>) -> i64 {
    x.and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0)
}

static PUERTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(Gi|Te|Fa|Fo|Tw|Ap|Po)").unwrap());

/// Lectura completa de un equipo. `walk(comunidad, oid)` es inyectable para probar sin red.
pub fn leer(
    comunidad: &str,
    prev: Option<&Value>,
    ahora: f64,
    walk: &dyn Fn(&str, &str) -> Result<Tabla, String>,
) -> Result<Value, String> {
    let w = |k: &str| walk(comunidad, oid(k));
    let base = walk(comunidad, "1.3.6.1.2.1.1")?;
    if base.is_empty() {
        return Ok(json!({"error": "sin respuesta SNMP", "ts": ahora as i64}));
    }
    let t = ahora;
    let (nombres, alias, oper, admin, vel) = (w("ifName")?, w("ifAlias")?, w("ifOper")?, w("ifAdmin")?, w("ifSpeed")?);
    let (entrada, salida, errores) = (w("ifIn")?, w("ifOut")?, w("ifErr")?);
    let prev_puertos: Vec<Value> = prev.and_then(|p| p.get("puertos")).and_then(Value::as_array).cloned().unwrap_or_default();
    let dt = t - prev.and_then(|p| p.get("t")).and_then(Value::as_f64).unwrap_or(t);
    let mut puertos = Vec::new();
    for (idx, nombre) in &nombres {
        if !PUERTO.is_match(nombre) {
            continue;
        }
        let (i, o) = (entero(get(&entrada, idx)), entero(get(&salida, idx)));
        let mut p = json!({
            "idx": idx, "nombre": nombre, "alias": get(&alias, idx).unwrap_or(""),
            "up": get(&oper, idx) == Some("1"), "admin": get(&admin, idx) == Some("1"),
            "velocidad": entero(get(&vel, idx)), "in": i, "out": o, "errores": entero(get(&errores, idx)),
        });
        let ant = prev_puertos.iter().find(|a| a.get("idx").and_then(Value::as_str) == Some(idx.as_str()));
        if let Some(ant) = ant
            && dt > 0.0
        {
            let ai = ant.get("in").and_then(Value::as_i64).unwrap_or(0);
            let ao = ant.get("out").and_then(Value::as_i64).unwrap_or(0);
            p["rx"] = json!(0.max(((i - ai) as f64 / dt) as i64));
            p["tx"] = json!(0.max(((o - ao) as f64 / dt) as i64));
        }
        puertos.push(p);
    }
    // MAC -> puerto (tabla de direcciones por VLAN)
    let mut macs = Map::new();
    let base_if = w("basePuerto")?;
    let mut vlans: Vec<String> = w("vlans")?.into_iter().map(|(k, _)| k.rsplit('.').next().unwrap_or("").to_string()).collect();
    if vlans.is_empty() {
        vlans.push("1".into());
    }
    for vlan in vlans {
        if vlan.parse::<i64>().map_err(|e| format!("invalid literal for int(): {e}"))? >= 1002 {
            continue;
        }
        let com_vlan = format!("{comunidad}@{vlan}");
        let mut base_vlan: Option<Tabla> = None; // el .py lo pide por cada MAC; el resultado es el mismo
        for (k, puerto) in walk(&com_vlan, oid("fdbPuerto"))? {
            let mac = k
                .split('.')
                .map(|x| x.parse::<u32>().map(|n| format!("{n:02x}")).map_err(|e| e.to_string()))
                .collect::<Result<Vec<_>, _>>()?
                .join(":");
            let mut ifidx = get(&base_if, &puerto).filter(|s| !s.is_empty()).map(str::to_string);
            if ifidx.is_none() {
                if base_vlan.is_none() {
                    base_vlan = Some(walk(&com_vlan, oid("basePuerto"))?);
                }
                ifidx = base_vlan.as_ref().and_then(|b| get(b, &puerto)).map(str::to_string);
            }
            if let Some(ifidx) = ifidx.filter(|s| !s.is_empty())
                && let Some(n) = get(&nombres, &ifidx)
            {
                macs.insert(mac, json!(n));
            }
        }
    }
    let (cdp_id, cdp_p) = (w("cdpId")?, w("cdpPuerto")?);
    let vecinos: Vec<Value> = cdp_id
        .iter()
        .map(|(k, v)| {
            json!({"equipo": v, "puerto_remoto": get(&cdp_p, k).unwrap_or(""),
                   "puerto": get(&nombres, k.split('.').next().unwrap_or("")).unwrap_or("")})
        })
        .collect();
    let (mem_u, mem_l) = (w("memUsada")?, w("memLibre")?);
    let suma = |t: &Tabla| t.iter().filter_map(|(_, v)| digitos(v)).sum::<i64>();
    let (mut mu, mut ml) = (suma(&mem_u), suma(&mem_l));
    if mu + ml == 0 {
        // IOS del 2901 publica RAM en CISCO-MEMORY-POOL-MIB.
        let (pu, pl) = (w("memPoolUsada")?, w("memPoolLibre")?);
        mu = 0;
        ml = 0;
        for (k, u) in &pu {
            if let (Some(u), Some(l)) = (digitos(u), get(&pl, k).and_then(digitos)) {
                mu += u;
                ml += l;
            }
        }
    }
    let cpu5: Vec<i64> = w("cpu5")?.iter().filter_map(|(_, v)| digitos(v)).collect();
    let (poe_t, poe_u) = (w("poeTotal")?, w("poeUso")?);
    let temps: Vec<i64> = w("temp")?.iter().filter_map(|(_, v)| digitos(v)).collect();
    Ok(json!({
        "ts": t as i64, "t": t, "descr": get(&base, "1.0").unwrap_or(""), "nombre": get(&base, "5.0").unwrap_or(""),
        "uptime": entero(get(&base, "3.0")) / 100,
        "cpu": cpu5.iter().max(),
        "mem": if mu + ml != 0 { json!(100.0 * mu as f64 / (mu + ml) as f64) } else { Value::Null },
        "temps": temps,
        "poe": {"total": suma(&poe_t), "uso": suma(&poe_u)},
        "puertos": puertos, "macs": macs, "vecinos": vecinos,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn tabla(p: &[(&str, &str)]) -> Tabla {
        p.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn leer_con(v: HashMap<String, Tabla>) -> Value {
        let walk = |_c: &str, o: &str| Ok(v.get(o).cloned().unwrap_or_default());
        leer("test", None, 1000.5, &walk).unwrap()
    }

    fn valores() -> HashMap<String, Tabla> {
        HashMap::from([
            ("1.3.6.1.2.1.1".to_string(), tabla(&[("1.0", "Cisco de prueba")])),
            (oid("cpu5").to_string(), tabla(&[("1", "0")])),
            (oid("temp").to_string(), tabla(&[("1", "52"), ("2", "22")])),
        ])
    }

    #[test]
    fn memoria_pool_router() {
        let mut v = valores();
        v.insert(oid("memPoolUsada").into(), tabla(&[("1", "25"), ("2", "5"), ("3", "999")]));
        v.insert(oid("memPoolLibre").into(), tabla(&[("1", "50"), ("2", "20")]));
        let d = leer_con(v);
        assert_eq!(d["mem"], json!(30.0));
        assert_eq!(d["cpu"], json!(0));
        assert_eq!(d["temps"], json!([52, 22]));
    }

    #[test]
    fn memoria_original_prioritaria() {
        let mut v = valores();
        v.insert(oid("memUsada").into(), tabla(&[("1", "40")]));
        v.insert(oid("memLibre").into(), tabla(&[("1", "60")]));
        v.insert(oid("memPoolUsada").into(), tabla(&[("1", "90")]));
        v.insert(oid("memPoolLibre").into(), tabla(&[("1", "10")]));
        assert_eq!(leer_con(v)["mem"], json!(40.0));
    }

    #[test]
    fn ausencia_no_se_convierte_en_cero() {
        assert_eq!(leer_con(valores())["mem"], Value::Null);
    }

    #[test]
    fn sin_respuesta() {
        let d = leer_con(HashMap::new());
        assert_eq!(d, json!({"error": "sin respuesta SNMP", "ts": 1000}));
    }

    #[test]
    fn puertos_macs_vecinos_y_caudal() {
        let mut v = valores();
        v.insert("1.3.6.1.2.1.1".into(), tabla(&[("1.0", "Cisco"), ("3.0", "12345"), ("5.0", "Sw-1")]));
        v.insert(oid("ifName").into(), tabla(&[("10", "Gi1/0/1"), ("11", "Vl1"), ("12", "Gi1/0/2")]));
        v.insert(oid("ifOper").into(), tabla(&[("10", "1"), ("12", "2")]));
        v.insert(oid("ifSpeed").into(), tabla(&[("10", "1000")]));
        v.insert(oid("ifIn").into(), tabla(&[("10", "5000")]));
        v.insert(oid("vlans").into(), tabla(&[("1.1", "1"), ("1.1002", "1")]));
        v.insert(oid("fdbPuerto").into(), tabla(&[("0.17.34.51.68.85", "1")]));
        v.insert(oid("basePuerto").into(), tabla(&[("1", "10")]));
        v.insert(oid("cdpId").into(), tabla(&[("12.1", "R1")]));
        v.insert(oid("cdpPuerto").into(), tabla(&[("12.1", "Gi0/1")]));
        let walk = |_c: &str, o: &str| Ok(v.get(o).cloned().unwrap_or_default());
        let prev = json!({"t": 990.5, "puertos": [{"idx": "10", "in": 4000, "out": 0}]});
        let d = leer("test", Some(&prev), 1000.5, &walk).unwrap();
        assert_eq!(d["uptime"], json!(123));
        assert_eq!(d["puertos"].as_array().unwrap().len(), 2);
        assert_eq!(
            d["puertos"][0],
            json!({"idx": "10", "nombre": "Gi1/0/1", "alias": "", "up": true, "admin": false, "velocidad": 1000, "in": 5000, "out": 0, "errores": 0, "rx": 100, "tx": 0})
        );
        assert_eq!(d["macs"], json!({"00:11:22:33:44:55": "Gi1/0/1"}));
        assert_eq!(d["vecinos"], json!([{"equipo": "R1", "puerto_remoto": "Gi0/1", "puerto": "Gi1/0/2"}]));
    }

    #[test]
    fn parsea_salida() {
        let s = ".1.3.6.1.2.1.1.1.0 \"Cisco IOS\"\n.1.3.6.1.2.1.1.3.0 12345\nNo Such Object\n.1.3.6.1.2.1.1 \n";
        assert_eq!(parsear_walk(s, "1.3.6.1.2.1.1"), tabla(&[("1.0", "Cisco IOS"), ("3.0", "12345"), ("0", "")]));
    }
}
