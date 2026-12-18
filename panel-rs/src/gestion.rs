use crate::{global::Global, historia, sesion::*};
use serde_json::{Value, json};
use std::sync::Mutex;
pub fn activo(c: &Value, k: &str) -> bool {
    c["modulos"][k].as_bool().unwrap_or(k != "correo")
}
pub fn usuarios(c: &Value) -> Vec<Value> {
    if let Some(u) = c["usuarios"].as_array() {
        return u.clone();
    }
    vec![json!({"nombre":"admin","rol":"admin","sal":c["sal"],"clave":c["clave"]})]
}
pub fn cookie(c: &Value, u: &Value, exp: i64) -> String {
    let id = hex::encode(json!([u["nombre"], u["rol"]]).to_string());
    format!(
        "{id}.{}",
        firmar(&format!("{}:{id}:{}", c["secreto"], u["clave"]), exp)
    )
}
pub fn identidad(g: &Global, h: Option<&str>, now: f64) -> Option<Value> {
    let c = g.datos.config.get();
    if c["secreto"].as_str().unwrap_or("").is_empty() {
        return None;
    }
    let raw = h?
        .split(';')
        .find_map(|x| x.trim().strip_prefix("infra_sesion="))?;
    let exp = raw.split('.').nth(1)?.parse::<i64>().ok()?;
    if exp as f64 <= now {
        return None;
    }
    usuarios(&c)
        .into_iter()
        .find(|u| iguales(raw.as_bytes(), cookie(&c, u, exp).as_bytes()))
}
pub fn permitir(v: &mut Vec<f64>, now: f64) -> bool {
    v.retain(|t| now - *t < 300.);
    if v.len() >= 5 {
        return false;
    }
    v.push(now);
    true
}
pub fn audit(g: &Global, n: &str, k: &str) {
    if let Err(e) = historia::abrir(&g.datos.dir)
        .and_then(|db| db.execute("insert into auditoria(quien,que) values(?,?)", [n, k]))
    {
        eprintln!("auditoria {e}")
    }
}
pub fn ajustes(c: &Value) -> Value {
    let mut correo = c["correo"].clone();
    if let Some(o) = correo.as_object_mut() {
        o.remove("clave");
    }
    json!({"usuarios":usuarios(c).iter().map(|u|json!({"nombre":u["nombre"],"rol":u["rol"]})).collect::<Vec<_>>(),"correo":correo,"activo":activo(c,"correo")})
}
pub fn autorizado(rol: &str, k: &str) -> bool {
    rol == "admin" || rol == "operador" && k == "reconocer"
}
pub fn cambiar(g: &Global, n: &str, k: &str, b: &Value) -> Result<(), String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _lock = LOCK.lock().unwrap();
    let mut c = g.datos.config.get();
    if k == "prueba" {
        audit(g, n, k);
        return crate::correo::prueba(&c["correo"]);
    }
    if k == "reconocer" {
        let db = historia::abrir(&g.datos.dir).map_err(|e| e.to_string())?;
        let filas = db
            .execute(
                "update incidencias set reconocida=? where host=? and fin is null",
                [n, b["host"].as_str().ok_or("host")?],
            )
            .map_err(|e| e.to_string())?;
        if filas == 0 {
            return Err("Sin incidencias registradas. Espera al siguiente muestreo.".into());
        }
    } else {
        if k == "correo" {
            let mut mail = b["correo"].clone();
            if !mail.is_object() {
                return Err("SMTP".into());
            }
            if mail["clave"].as_str().unwrap_or("").is_empty() {
                mail["clave"] = c["correo"]["clave"].clone()
            }
            c["correo"] = mail;
            c["modulos"]["correo"] = json!(b["activo"] == true);
        } else {
            let nombre = b["nombre"]
                .as_str()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .ok_or("nombre")?;
            let mut us = usuarios(&c);
            let mut u = us
                .iter()
                .find(|u| u["nombre"] == nombre)
                .cloned()
                .unwrap_or(json!({"nombre":nombre}));
            us.retain(|u| u["nombre"] != nombre);
            if b["borrar"] != true {
                if !matches!(b["rol"].as_str(), Some("lector" | "admin" | "operador")) {
                    return Err("rol".into());
                }
                u["rol"] = b["rol"].clone();
                if let Some(p) = b["clave"].as_str().filter(|x| !x.is_empty()) {
                    asignar(&mut u, p);
                }
                if u["clave"].is_null() {
                    return Err("falta clave".into());
                }
                us.push(u);
            }
            if !us.iter().any(|u| u["rol"] == "admin") {
                return Err("Debe quedar un admin".into());
            }
            c["usuarios"] = json!(us);
            for key in ["clave", "sal"] {
                c.as_object_mut().unwrap().remove(key);
            }
        }
        g.datos.config.guardar(&c).map_err(|e| e.to_string())?;
        if k == "correo" {
            crate::correo::arrancar(g);
        }
    }
    audit(g, n, &format!("{k} {} {}", b["nombre"], b["host"]));
    Ok(())
}
pub fn logo(nombre: &str, b: &[u8]) -> bool {
    b.len() <= 1048576
        && match nombre {
            "logo.png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
            "logo.svg" => std::str::from_utf8(b).is_ok_and(|v| {
                v.trim_start().starts_with("<svg ") || v.trim_start().starts_with("<svg>")
            }),
            _ => false,
        }
}
#[test]
fn permisos_limite_logo() {
    assert!(!autorizado("lector", "usuarios"));
    assert!(autorizado("operador", "reconocer"));
    assert!(!autorizado("operador", "correo"));
    let mut v = vec![];
    for _ in 0..5 {
        assert!(permitir(&mut v, 0.))
    }
    assert!(!permitir(&mut v, 299.));
    assert!(permitir(&mut v, 300.));
    assert!(!logo("logo.png", b"<svg>"));
    assert!(!logo("logo.svg", b"<script>"));
}

/// El instalador aporta una línea por usuario, sin exponer claves en argv.
pub fn preparar(datos: &crate::ficheros::Datos, nombre: &str) -> Result<(), String> {
    let mut c = datos.config.get();
    if nombre.trim().is_empty() || c.get("secreto").is_some() || !c.is_object() {
        return Err("plantilla o nombre inválido".into());
    }
    let mut us = c["usuarios"].as_array().cloned().ok_or("faltan usuarios")?;
    if !us.iter().any(|u| u["rol"] == "admin") {
        return Err("falta admin".into());
    }
    for u in &mut us {
        if u["rol"] == "admin" {
            u["nombre"] = json!(nombre.trim())
        }
        let mut p = String::new();
        std::io::stdin()
            .read_line(&mut p)
            .map_err(|e| e.to_string())?;
        let p = p.trim_end_matches(['\r', '\n']);
        if p.is_empty() {
            return Err("clave vacía".into());
        }
        asignar(u, p);
    }
    if us.iter().filter(|u| u["nombre"] == nombre.trim()).count() != 1 {
        return Err("nombre duplicado".into());
    }
    c["usuarios"] = json!(us);
    c["secreto"] = json!(hex::encode(aleatorio(32)));
    datos.config.guardar(&c).map_err(|e| e.to_string())
}
fn asignar(u: &mut Value, p: &str) {
    let sal = aleatorio(16);
    u["sal"] = json!(hex::encode(&sal));
    u["clave"] = json!(scrypt_hex(p, &sal));
}
