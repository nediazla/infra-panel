//! Pequeñas equivalencias con Python para que los textos y las condiciones salgan idénticos.

use serde_json::Value;

/// «Verdad» de Python: None, False, 0, "", [] y {} son falsos.
pub fn verdad(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `str(x)` de Python dentro de un f-string.
pub fn texto(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        Some(Value::Bool(true)) => "True".into(),
        Some(Value::Bool(false)) => "False".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => {
            if n.is_f64() {
                let f = n.as_f64().unwrap_or(0.0);
                if f.fract() == 0.0 && f.abs() < 1e16 { format!("{f:.1}") } else { format!("{f}") }
            } else {
                n.to_string()
            }
        }
        Some(o) => o.to_string(),
    }
}

/// `f"{x:.0f}"` (Rust y Python redondean igual: al par en el empate).
pub fn fmt0(x: f64) -> String {
    format!("{x:.0}")
}

/// Número como f64 (0 si falta o no es número), para comparaciones.
pub fn f(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn textos_como_python() {
        assert_eq!(texto(Some(&json!(85))), "85");
        assert_eq!(texto(Some(&json!(85.0))), "85.0");
        assert_eq!(texto(Some(&json!(85.5))), "85.5");
        assert_eq!(texto(None), "None");
        assert_eq!(texto(Some(&json!("Warning"))), "Warning");
        assert!(!verdad(Some(&json!({}))) && !verdad(Some(&json!(0))) && verdad(Some(&json!("x"))));
    }
}
