//! Reportes de los agentes: validación de la extensión GPU y muestra para la historia.

use crate::historia::Muestra;
use serde_json::Value;

/// Valida la extensión opcional `gpus` sin admitir booleanos, NaN ni coerciones (como `validar_gpus` del `.py`).
pub fn validar_gpus(rep: &Value) -> Result<(), String> {
    let Some(gpus) = rep.get("gpus") else { return Ok(()) };
    let Some(gpus) = gpus.as_array().filter(|g| g.len() <= 32) else {
        return Err("gpus debe ser una lista de hasta 32 GPUs".into());
    };
    let limites: [(&str, f64, f64); 6] = [
        ("util", 0.0, 100.0),
        ("vram_usada", 0.0, 16_777_216.0),
        ("vram_total", 1.0, 16_777_216.0),
        ("temp", -50.0, 200.0),
        ("watts", 0.0, 100_000.0),
        ("limite_w", 0.0, 100_000.0),
    ];
    for gpu in gpus {
        let nombre_ok = gpu
            .get("nombre")
            .and_then(Value::as_str)
            .map(|n| (1..=256).contains(&n.trim().chars().count()))
            .unwrap_or(false);
        if !gpu.is_object() || !nombre_ok {
            return Err("nombre de GPU inválido".into());
        }
        for (campo, min, max) in limites {
            // is_number excluye booleanos y cadenas; serde_json nunca produce NaN/inf
            let v = gpu.get(campo).filter(|v| v.is_number()).and_then(Value::as_f64);
            match v {
                Some(x) if x.is_finite() && min <= x && x <= max => {}
                _ => return Err(format!("métrica GPU inválida: {campo}")),
            }
        }
        if gpu["vram_usada"].as_f64() > gpu["vram_total"].as_f64() {
            return Err("VRAM usada superior al total".into());
        }
    }
    Ok(())
}

fn num(v: &Value, k: &str) -> Result<f64, String> {
    v.get(k).and_then(Value::as_f64).ok_or_else(|| format!("falta {k}"))
}

fn pct(usado: f64, total: f64) -> Result<f64, String> {
    if total == 0.0 { Err("total 0".into()) } else { Ok(100.0 * usado / total) }
}

/// Muestra que el `.py` guarda al recibir un reporte. Un reporte al que le falta algo que el `.py` usa
/// (allí sería una excepción y la conexión se cortaría) da error en vez de `panic`.
pub fn muestra_de_reporte(rep: &Value, ping_ms: Option<f64>) -> Result<Muestra, String> {
    let m = rep.get("memoria").ok_or("falta memoria")?;
    let discos = rep.get("discos").and_then(Value::as_array).ok_or("falta discos")?;
    let red = rep.get("red").and_then(Value::as_array).ok_or("falta red")?;
    let raiz = discos.iter().find(|d| d.get("punto").and_then(Value::as_str) == Some("/")).or(discos.first());
    let disco = match raiz {
        Some(d) => Some(pct(num(d, "usado")?, num(d, "total")?)?),
        None => None,
    };
    let mut rx = 0.0;
    let mut tx = 0.0;
    for i in red {
        rx += num(i, "rx")?;
        tx += num(i, "tx")?;
    }
    let gpu = rep.get("gpus").and_then(Value::as_array).and_then(|g| g.first());
    let (g_util, g_vram, g_temp, g_w) = match gpu {
        Some(g) => (
            Some(num(g, "util")?),
            Some(pct(num(g, "vram_usada")?, num(g, "vram_total")?)?),
            Some(num(g, "temp")?),
            Some(num(g, "watts")?),
        ),
        None => (None, None, None, None),
    };
    Ok(Muestra {
        cpu: Some(num(rep, "cpu")?),
        mem: Some(pct(num(m, "usada")?, num(m, "total")?)?),
        disco,
        rx: Some(rx),
        tx: Some(tx),
        ping: ping_ms,
        gpu: g_util,
        vram: g_vram,
        gpu_temp: g_temp,
        gpu_w: g_w,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reporte() -> Value {
        json!({"recibido": 1000, "cpu": 0, "memoria": {"usada": 0, "total": 100}, "discos": [], "servicios": [],
               "actualizaciones": {}, "temperaturas": [], "red": []})
    }

    fn gpu() -> Value {
        json!({"nombre": "RTX 3060", "util": 25, "vram_usada": 3072, "vram_total": 12288, "temp": 50, "watts": 75.5, "limite_w": 170})
    }

    fn con_gpus(g: Value) -> Value {
        let mut r = reporte();
        r["gpus"] = g;
        r
    }

    #[test]
    fn reporte_sin_gpu() {
        let r = reporte();
        assert!(validar_gpus(&r).is_ok());
        let m = muestra_de_reporte(&r, None).unwrap();
        assert_eq!(m.gpu, None);
        assert_eq!((m.cpu, m.mem, m.disco, m.rx, m.tx), (Some(0.0), Some(0.0), None, Some(0.0), Some(0.0)));
    }

    #[test]
    fn reporte_varias_gpu() {
        let mut g2 = gpu();
        g2["util"] = json!(99);
        let r = con_gpus(json!([gpu(), g2]));
        assert!(validar_gpus(&r).is_ok());
        let m = muestra_de_reporte(&r, Some(1.2)).unwrap();
        assert_eq!((m.gpu, m.vram, m.gpu_temp, m.gpu_w, m.ping), (Some(25.0), Some(25.0), Some(50.0), Some(75.5), Some(1.2)));
    }

    #[test]
    fn rechaza_tipos_y_numeros_invalidos() {
        for (campo, valor) in [
            ("util", json!(true)),
            ("util", json!("25")),
            ("util", json!(-1)),
            ("util", json!(101)),
            ("vram_total", json!(0)),
            ("vram_usada", json!(20000)),
            ("nombre", json!([])),
            ("nombre", json!("   ")),
        ] {
            let mut g = gpu();
            g[campo] = valor.clone();
            assert!(validar_gpus(&con_gpus(json!([g]))).is_err(), "{campo}={valor}");
        }
        let mut sin = gpu();
        sin.as_object_mut().unwrap().remove("watts");
        assert!(validar_gpus(&con_gpus(json!([sin]))).is_err());
        let muchas: Vec<Value> = (0..33).map(|_| gpu()).collect();
        for v in [json!({}), json!("gpu"), json!([null]), json!(muchas)] {
            assert!(validar_gpus(&con_gpus(v)).is_err());
        }
    }

    #[test]
    fn gpu_booleano_rechazado() {
        let mut g = gpu();
        g["temp"] = json!(false);
        assert_eq!(validar_gpus(&con_gpus(json!([g]))), Err("métrica GPU inválida: temp".into()));
    }

    #[test]
    fn lista_vacia() {
        let r = con_gpus(json!([]));
        assert!(validar_gpus(&r).is_ok());
        assert_eq!(muestra_de_reporte(&r, None).unwrap().vram, None);
    }

    #[test]
    fn disco_raiz_o_el_primero() {
        let mut r = reporte();
        r["discos"] = json!([{"punto": "/datos", "usado": 1, "total": 4}, {"punto": "/", "usado": 1, "total": 2}]);
        r["red"] = json!([{"rx": 5, "tx": 1}, {"rx": 7, "tx": 2}]);
        let m = muestra_de_reporte(&r, None).unwrap();
        assert_eq!((m.disco, m.rx, m.tx), (Some(50.0), Some(12.0), Some(3.0)));
        r["discos"] = json!([{"punto": "/datos", "usado": 1, "total": 4}]);
        assert_eq!(muestra_de_reporte(&r, None).unwrap().disco, Some(25.0));
    }

    #[test]
    fn reporte_campos_ausentes_no_panic() {
        for quitar in ["memoria", "discos", "red", "cpu"] {
            let mut r = reporte();
            r.as_object_mut().unwrap().remove(quitar);
            assert!(muestra_de_reporte(&r, None).is_err(), "{quitar}");
        }
        let mut r = reporte();
        r["memoria"]["total"] = json!(0);
        assert!(muestra_de_reporte(&r, None).is_err());
        r = reporte();
        r["discos"] = json!([{"punto": "/", "usado": 1, "total": 0}]);
        assert!(muestra_de_reporte(&r, None).is_err());
        r = reporte();
        r["red"] = json!([{"rx": "x"}]);
        assert!(muestra_de_reporte(&r, None).is_err());
        assert!(muestra_de_reporte(&json!("no es objeto"), None).is_err());
    }
}
