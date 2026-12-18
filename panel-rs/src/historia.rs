//! Historia en SQLite (`historia.sqlite`): mismo esquema, consultas y migración que el `.py`.

use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, ToSql, params};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::time::Duration;

pub const RETENCION_DIAS: i64 = 30;

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Muestra {
    pub cpu: Option<f64>,
    pub mem: Option<f64>,
    pub disco: Option<f64>,
    pub rx: Option<f64>,
    pub tx: Option<f64>,
    pub ping: Option<f64>,
    pub watts: Option<f64>,
    pub temp: Option<f64>,
    pub gpu: Option<f64>,
    pub vram: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_w: Option<f64>,
}

static PREPARADAS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Conexión nueva (como `db()` del `.py`); el esquema y la migración solo la primera vez por carpeta.
pub fn abrir(dir: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(dir.join("historia.sqlite"))?;
    c.busy_timeout(Duration::from_secs(30))?;
    let mut hechas = PREPARADAS.lock().unwrap_or_else(|e| e.into_inner());
    if hechas.iter().any(|d| d == dir) {
        return Ok(c);
    }
    preparar(&c)?;
    hechas.push(dir.to_path_buf());
    Ok(c)
}

fn preparar(c: &Connection) -> rusqlite::Result<()> {
    // WAL: las lecturas largas (panorama, historia) no bloquean a los bucles que escriben
    c.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS auditoria(quien TEXT,que TEXT,ts INTEGER DEFAULT(unixepoch()));
         CREATE TABLE IF NOT EXISTS incidencias(host TEXT,nivel TEXT,texto TEXT,inicio INTEGER,fin INTEGER,reconocida TEXT);
         CREATE TABLE IF NOT EXISTS mensual(mes TEXT,tipo TEXT,id TEXT,ok INTEGER,total INTEGER,detalle TEXT,PRIMARY KEY(mes,tipo,id));
         CREATE INDEX IF NOT EXISTS abiertas ON incidencias(fin);
         CREATE TABLE IF NOT EXISTS cola(id INTEGER PRIMARY KEY,host TEXT,tipo TEXT,inicio INTEGER,proximo INTEGER,intentos INTEGER DEFAULT 0,enviado INTEGER,contenido TEXT);
         CREATE TABLE IF NOT EXISTS m (host TEXT, ts INTEGER, cpu REAL, mem REAL, disco REAL, rx INTEGER, tx INTEGER, ping REAL);
         CREATE INDEX IF NOT EXISTS m_host_ts ON m(host, ts);
         CREATE TABLE IF NOT EXISTS resumen (ts INTEGER, online INTEGER, total INTEGER, critico INTEGER, aviso INTEGER, sv_ok INTEGER, sv_total INTEGER);
         CREATE INDEX IF NOT EXISTS resumen_ts ON resumen(ts);
         CREATE TABLE IF NOT EXISTS servicio (ts INTEGER, id TEXT, ok INTEGER, ms REAL);
         CREATE INDEX IF NOT EXISTS servicio_id_ts ON servicio(id, ts);
         CREATE TABLE IF NOT EXISTS red_evento (ts INTEGER, mac TEXT, tipo TEXT, nombre TEXT, detalle TEXT);
         CREATE INDEX IF NOT EXISTS red_evento_ts ON red_evento(ts);",
    )?;
    let cols: Vec<String> = c
        .prepare("PRAGMA table_info(m)")?
        .query_map([], |f| f.get::<_, String>(1))?
        .collect::<Result<_, _>>()?;
    for col in ["watts", "temp", "gpu", "vram", "gpu_temp", "gpu_w"] {
        if !cols.iter().any(|c| c == col) {
            c.execute(&format!("ALTER TABLE m ADD COLUMN {col} REAL"), [])?;
        }
    }
    Ok(())
}

pub fn guardar_muestra(c: &Connection, host: &str, m: &Muestra, ts: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO m (host, ts, cpu, mem, disco, rx, tx, ping, watts, temp, gpu, vram, gpu_temp, gpu_w) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        params![host, ts, m.cpu, m.mem, m.disco, m.rx, m.tx, m.ping, m.watts, m.temp, m.gpu, m.vram, m.gpu_temp, m.gpu_w],
    )?;
    Ok(())
}

/// Valor de SQLite a JSON conservando entero/real/nulo como hace Python.
pub fn a_json(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Blob(_) => Value::Null,
    }
}

/// Paso como lo calcula Python. En `historia` es `max(30, horas*3600 // 240)` con `horas` real: si gana el
/// cociente, el paso es REAL y SQLite divide en coma flotante (en la práctica no agrupa). Se reproduce tal cual.
enum Paso {
    Entero(i64),
    Real(f64),
}

impl ToSql for Paso {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match self {
            Paso::Entero(i) => ToSqlOutput::from(*i),
            Paso::Real(f) => ToSqlOutput::from(*f),
        })
    }
}

fn filas(c: &Connection, sql: &str, p: &[&dyn ToSql], claves: &[&str]) -> rusqlite::Result<Vec<Map<String, Value>>> {
    let mut st = c.prepare(sql)?;
    let r = st
        .query_map(p, |f| {
            let mut m = Map::new();
            for (i, k) in claves.iter().enumerate() {
                m.insert((*k).to_string(), a_json(f.get_ref(i)?));
            }
            Ok(m)
        })?
        .collect();
    r
}

pub fn historia(c: &Connection, host: &str, horas: f64, ahora: f64) -> rusqlite::Result<Value> {
    let desde = (ahora - horas * 3600.0) as i64;
    let q = (horas * 3600.0 / 240.0).floor();
    let paso = if q > 30.0 { Paso::Real(q) } else { Paso::Entero(30) };
    let f = filas(
        c,
        "SELECT ts/?*? AS t, AVG(cpu), AVG(mem), AVG(disco), AVG(rx), AVG(tx), AVG(ping), AVG(watts), AVG(temp), AVG(gpu), AVG(vram), AVG(gpu_temp), AVG(gpu_w) FROM m \
         WHERE host=? AND ts>=? GROUP BY t ORDER BY t",
        &[&paso, &paso, &host, &desde],
        &["t", "cpu", "mem", "disco", "rx", "tx", "ping", "watts", "temp", "gpu", "vram", "gpu_temp", "gpu_w"],
    )?;
    Ok(Value::Array(f.into_iter().map(Value::Object).collect()))
}

/// Historial de todos los equipos a la vez (dashboard de inicio), en ~120 tramos.
pub fn panorama(c: &Connection, horas: f64, ahora: f64) -> rusqlite::Result<Value> {
    let desde = (ahora - horas * 3600.0) as i64;
    let paso = 60.max((horas * 3600.0 / 120.0).floor() as i64);
    let claves = ["host", "t", "cpu", "mem", "rx", "tx", "ping", "watts", "temp", "gpu", "vram", "gpu_temp", "gpu_w"];
    let f = filas(
        c,
        "SELECT host, ts/?*? AS t, AVG(cpu), AVG(mem), AVG(rx), AVG(tx), AVG(ping), AVG(watts), AVG(temp), AVG(gpu), AVG(vram), AVG(gpu_temp), AVG(gpu_w) FROM m \
         WHERE ts>=? GROUP BY host, t ORDER BY host, t",
        &[&paso, &paso, &desde],
        &claves,
    )?;
    let mut hosts = Map::new();
    for mut m in f {
        let h = match m.remove("host") {
            Some(Value::String(s)) => s,
            Some(Value::Null) | None => "None".to_string(),
            Some(o) => o.to_string(),
        };
        hosts.entry(h).or_insert_with(|| json!([])).as_array_mut().unwrap().push(Value::Object(m));
    }
    let res = filas(
        c,
        "SELECT ts/?*? AS t, AVG(online), AVG(total), AVG(critico), AVG(aviso), AVG(sv_ok), AVG(sv_total) FROM resumen \
         WHERE ts>=? GROUP BY t ORDER BY t",
        &[&paso, &paso, &desde],
        &["t", "online", "total", "critico", "aviso", "sv_ok", "sv_total"],
    )?;
    Ok(json!({
        "paso": paso,
        "desde": desde.div_euclid(paso) * paso,
        "hasta": (ahora as i64).div_euclid(paso) * paso,
        "hosts": hosts,
        "resumen": res.into_iter().map(Value::Object).collect::<Vec<_>>(),
    }))
}

pub fn limpiar(c: &Connection, ahora: i64) -> rusqlite::Result<()> {
    let limite = ahora - RETENCION_DIAS * 86400;
    for tabla in ["m", "resumen", "servicio"] {
        c.execute(&format!("DELETE FROM {tabla} WHERE ts < ?"), [limite])?;
    }
    c.execute("DELETE FROM red_evento WHERE ts < ?", [ahora - 365 * 86400])?; // el historial de la red, un año
    Ok(())
}

pub fn guardar_resumen(c: &Connection, fila: [i64; 7]) -> rusqlite::Result<()> {
    c.execute("INSERT INTO resumen VALUES (?,?,?,?,?,?,?)", fila)?;
    Ok(())
}

/// (ts, id, ok, ms)
pub fn guardar_servicios(c: &mut Connection, filas: &[(i64, String, i64, Option<f64>)]) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    for (ts, id, ok, ms) in filas {
        tx.execute("INSERT INTO servicio (ts, id, ok, ms) VALUES (?,?,?,?)", params![ts, id, ok, ms])?;
    }
    tx.commit()
}

/// (ts, mac, tipo, nombre, detalle)
pub type EventoRed = (i64, String, String, String, String);

pub fn guardar_eventos_red(c: &mut Connection, ev: &[EventoRed]) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    for (ts, mac, tipo, nombre, detalle) in ev {
        tx.execute("INSERT INTO red_evento VALUES (?,?,?,?,?)", params![ts, mac, tipo, nombre, detalle])?;
    }
    tx.commit()
}

pub fn eventos_red(c: &Connection) -> rusqlite::Result<Vec<Value>> {
    let f = filas(
        c,
        "SELECT ts, mac, tipo, nombre, detalle FROM red_evento ORDER BY ts DESC LIMIT 300",
        &[],
        &["ts", "mac", "tipo", "nombre", "detalle"],
    )?;
    Ok(f.into_iter().map(Value::Object).collect())
}

/// Uptime de 24 h y 7 días por servicio y los últimos cambios de estado (caídas y vueltas).
pub fn historia_servicios(c: &Connection, ahora: i64) -> rusqlite::Result<Value> {
    let mut st = c.prepare("SELECT id, ts, ok FROM servicio WHERE ts >= ? ORDER BY id, ts")?;
    let filas: Vec<(String, i64, i64)> = st
        .query_map([ahora - 7 * 86400], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))?
        .collect::<Result<_, _>>()?;
    // orden de inserción como el dict de Python
    let mut uptime: Vec<(String, [i64; 4])> = Vec::new();
    let mut eventos: Vec<(i64, String, bool)> = Vec::new();
    let mut previo: std::collections::HashMap<String, i64> = Default::default();
    for (sid, ts, ok) in filas {
        let pos = match uptime.iter().position(|(k, _)| *k == sid) {
            Some(p) => p,
            None => {
                uptime.push((sid.clone(), [0; 4]));
                uptime.len() - 1
            }
        };
        let u = &mut uptime[pos].1;
        u[2] += ok;
        u[3] += 1;
        if ts >= ahora - 86400 {
            u[0] += ok;
            u[1] += 1;
        }
        if let Some(p) = previo.get(&sid)
            && *p != ok
        {
            eventos.push((ts, sid.clone(), ok != 0));
        }
        previo.insert(sid, ok);
    }
    let pct = |a: i64, b: i64| if b > 0 { json!(redondear(100.0 * a as f64 / b as f64, 2)) } else { Value::Null };
    let mut up = Map::new();
    for (k, v) in uptime {
        up.insert(k, json!({"h24": pct(v[0], v[1]), "d7": pct(v[2], v[3]), "desde": null}));
    }
    // sorted(key=-ts) es estable: a igual ts conserva el orden de llegada
    eventos.sort_by_key(|e| -e.0);
    let ev: Vec<Value> = eventos.into_iter().take(25).map(|(ts, id, ok)| json!({"ts": ts, "id": id, "ok": ok})).collect();
    Ok(json!({"uptime": up, "eventos": ev}))
}

/// `round(x, n)` de Python (al par en el empate exacto; suficiente para porcentajes).
pub fn redondear(x: f64, n: i32) -> f64 {
    let f = 10f64.powi(n);
    let y = x * f;
    let r = y.round();
    let r = if (y - y.trunc()).abs() == 0.5 && r % 2.0 != 0.0 { r - y.signum() } else { r };
    r / f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migracion_conserva_filas_indices_y_null() {
        let d = tempfile::tempdir().unwrap();
        {
            let c = Connection::open(d.path().join("historia.sqlite")).unwrap();
            c.execute("CREATE TABLE m (host TEXT, ts INTEGER, cpu REAL, mem REAL, disco REAL, rx INTEGER, tx INTEGER, ping REAL)", []).unwrap();
            c.execute("INSERT INTO m VALUES ('viejo', 1000, 42, 30, 20, 1, 2, 3)", []).unwrap();
        }
        for _ in 0..2 {
            let c = abrir(d.path()).unwrap();
            let fila: (String, f64, Option<f64>, Option<f64>, Option<f64>, Option<f64>) = c
                .query_row("SELECT host, cpu, gpu, vram, gpu_temp, gpu_w FROM m", [], |f| {
                    Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?, f.get(5)?))
                })
                .unwrap();
            assert_eq!(fila, ("viejo".into(), 42.0, None, None, None, None));
            let idx: Vec<String> =
                c.prepare("PRAGMA index_list(m)").unwrap().query_map([], |f| f.get(1)).unwrap().map(|x| x.unwrap()).collect();
            assert!(idx.contains(&"m_host_ts".to_string()));
        }
        let c = abrir(d.path()).unwrap();
        let h = historia(&c, "viejo", 1.0, 1000.0).unwrap();
        assert_eq!(h[0]["gpu"], Value::Null);
    }

    fn con_muestras() -> (tempfile::TempDir, Connection) {
        let d = tempfile::tempdir().unwrap();
        let c = abrir(d.path()).unwrap();
        for (i, ts) in [100_000i64, 100_010, 100_050, 100_400].iter().enumerate() {
            let m = Muestra { cpu: Some(i as f64), rx: Some(10.0), ..Default::default() };
            guardar_muestra(&c, "a", &m, *ts).unwrap();
        }
        guardar_muestra(&c, "b", &Muestra { ping: Some(1.5), ..Default::default() }, 100_020).unwrap();
        (d, c)
    }

    #[test]
    fn historia_una_hora_agrupa_por_30s_con_t_entero() {
        // con horas=1, Python: paso = max(30, 15.0) = 30 (entero)
        let (_d, c) = con_muestras();
        let h = historia(&c, "a", 1.0, 100_500.0).unwrap();
        assert_eq!(
            h,
            json!([
                {"t": 99990, "cpu": 0.5, "mem": null, "disco": null, "rx": 10.0, "tx": null, "ping": null, "watts": null, "temp": null, "gpu": null, "vram": null, "gpu_temp": null, "gpu_w": null},
                {"t": 100050, "cpu": 2.0, "mem": null, "disco": null, "rx": 10.0, "tx": null, "ping": null, "watts": null, "temp": null, "gpu": null, "vram": null, "gpu_temp": null, "gpu_w": null},
                {"t": 100380, "cpu": 3.0, "mem": null, "disco": null, "rx": 10.0, "tx": null, "ping": null, "watts": null, "temp": null, "gpu": null, "vram": null, "gpu_temp": null, "gpu_w": null}
            ])
        );
    }

    #[test]
    fn historia_24h_paso_real_como_python() {
        // con horas=24, Python: paso = 360.0 (real) -> t real y sin agrupar
        let (_d, c) = con_muestras();
        let h = historia(&c, "a", 24.0, 100_500.0).unwrap();
        assert_eq!(h.as_array().unwrap().len(), 4);
        assert_eq!(h[0]["t"], json!(100000.0));
    }

    #[test]
    fn panorama_como_python() {
        let (_d, c) = con_muestras();
        guardar_resumen(&c, [100_000, 5, 6, 1, 0, 3, 4]).unwrap();
        let p = panorama(&c, 1.0, 100_500.0).unwrap();
        assert_eq!(p["paso"], json!(60));
        assert_eq!(p["desde"], json!(96900 / 60 * 60));
        assert_eq!(p["hasta"], json!(100_500 / 60 * 60));
        assert_eq!(p["hosts"]["a"].as_array().unwrap().len(), 3);
        assert_eq!(p["hosts"]["a"][0], json!({"t": 99960, "cpu": 0.5, "mem": null, "rx": 10.0, "tx": null, "ping": null, "watts": null, "temp": null, "gpu": null, "vram": null, "gpu_temp": null, "gpu_w": null}));
        assert_eq!(p["hosts"]["b"][0]["ping"], json!(1.5));
        assert_eq!(p["resumen"], json!([{"t": 99960, "online": 5.0, "total": 6.0, "critico": 1.0, "aviso": 0.0, "sv_ok": 3.0, "sv_total": 4.0}]));
    }

    #[test]
    fn historia_servicios_uptime_y_eventos() {
        let d = tempfile::tempdir().unwrap();
        let mut c = abrir(d.path()).unwrap();
        let ahora = 1_000_000;
        let f = vec![
            (ahora - 2 * 86400, "web".to_string(), 1, Some(5.0)),
            (ahora - 100, "web".to_string(), 0, None),
            (ahora - 50, "web".to_string(), 1, Some(4.0)),
            (ahora - 10, "otro".to_string(), 1, Some(1.0)),
        ];
        guardar_servicios(&mut c, &f).unwrap();
        let h = historia_servicios(&c, ahora).unwrap();
        assert_eq!(h["uptime"]["web"], json!({"h24": 50.0, "d7": 66.67, "desde": null}));
        assert_eq!(h["uptime"]["otro"], json!({"h24": 100.0, "d7": 100.0, "desde": null}));
        assert_eq!(h["eventos"], json!([{"ts": ahora - 50, "id": "web", "ok": true}, {"ts": ahora - 100, "id": "web", "ok": false}]));
    }
}
