//! Sesión (cookie `infra_sesion` firmada con HMAC-SHA256) y clave (scrypt), compatibles con el `.py`.

use crate::ficheros::Datos;
use hmac::{Hmac, KeyInit, Mac};
use regex::Regex;
use serde_json::{Value, json};
use sha2::Sha256;
use std::sync::LazyLock;

pub const SESION_H: i64 = 24 * 30;

/// Comparación en tiempo constante (como `hmac.compare_digest`).
pub fn iguales(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn firmar(secreto: &str, exp: i64) -> String {
    let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(secreto.as_bytes()).expect("HMAC admite cualquier clave");
    m.update(exp.to_string().as_bytes());
    format!("{exp}.{}", hex::encode(m.finalize().into_bytes()))
}

static COOKIE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"infra_sesion=(\d+)\.([0-9a-f]+)").unwrap());

pub fn sesion_valida(secreto: &str, cookie: Option<&str>, ahora: f64) -> bool {
    if secreto.is_empty() {
        return false; // con la clave vacía cualquiera podría firmar
    }
    let Some(c) = COOKIE.captures(cookie.unwrap_or("")) else { return false };
    let Ok(exp) = c[1].parse::<i64>() else { return false }; // una expiración que desborda nunca la firmó el panel
    (exp as f64) > ahora && iguales(firmar(secreto, exp).as_bytes(), format!("{}.{}", &c[1], &c[2]).as_bytes())
}

fn scrypt_hex(clave: &str, sal: &[u8]) -> String {
    let p = scrypt::Params::new(14, 8, 1).expect("parámetros scrypt");
    let mut out = [0u8; 64]; // hashlib.scrypt da 64 bytes por defecto
    scrypt::scrypt(clave.as_bytes(), sal, &p, &mut out).expect("scrypt");
    hex::encode(out)
}

pub fn clave_ok(config: &Value, clave: &str) -> bool {
    let (Some(sal), Some(guardada)) = (config.get("sal").and_then(Value::as_str), config.get("clave").and_then(Value::as_str)) else {
        return false;
    };
    let Ok(sal) = hex::decode(sal) else { return false };
    iguales(scrypt_hex(clave, &sal).as_bytes(), guardada.as_bytes())
}

fn aleatorio(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("getrandom");
    b
}

/// Primer arranque: crea `config.json` (secreto, sal y clave) y `agentes.json` si no existen.
pub fn inicializar(datos: &Datos) -> std::io::Result<()> {
    std::fs::create_dir_all(&datos.dir)?;
    if !datos.config.ruta.exists() {
        let clave = std::env::var("CLAVE_INICIAL").ok().filter(|c| !c.is_empty()).unwrap_or_else(|| {
            use base64::Engine;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(aleatorio(12)) // = secrets.token_urlsafe(12)
        });
        let sal = aleatorio(16);
        datos.config.guardar(&json!({"secreto": hex::encode(aleatorio(32)), "sal": hex::encode(&sal), "clave": scrypt_hex(&clave, &sal)}))?;
        println!("clave inicial del panel: {clave}");
    }
    if !datos.agentes.ruta.exists() {
        datos.agentes.guardar(&json!({}))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "secreto-prueba";

    #[test]
    fn firma_igual_que_python() {
        assert_eq!(firmar(S, 2_000_000_000), "2000000000.9fd6ecd8966cdeac26efd4b4dca8c1e564c7b1a2fc2715611b564a305e002fd7");
    }

    #[test]
    fn clave_de_python() {
        let c = json!({"sal": "00112233445566778899aabbccddeeff",
            "clave": "93dc172fdc9cc7db405a87d60ab2403a2edb0e85d41d448c84882ec3f4f80f632fd962b966e7a9952d693132f6bdf30768745a51e1f37a78b1d283d4d4f9bd80"});
        assert!(clave_ok(&c, "clave buena"));
        assert!(!clave_ok(&c, "clave mala"));
        assert!(!clave_ok(&json!({}), "clave buena"));
    }

    #[test]
    fn sesion_buena_y_caducada() {
        let c = format!("infra_sesion={}", firmar(S, 2_000_000_000));
        assert!(sesion_valida(S, Some(&c), 1_999_999_999.0));
        assert!(!sesion_valida(S, Some(&c), 2_000_000_000.0));
        assert!(!sesion_valida("otro", Some(&c), 1.0));
        assert!(!sesion_valida(S, None, 1.0));
    }

    #[test]
    fn cookie_rara_401() {
        let buena = firmar(S, 2_000_000_000);
        for c in ["infra_sesion=abc", "infra_sesion=99999999999999999999.ab", "infra_sesion=", "infra_sesion=02000000000.ab", "x=1"] {
            assert!(!sesion_valida(S, Some(c), 1.0), "{c}");
        }
        let lista = format!("tema=oscuro; infra_sesion={buena}; otra=1");
        assert!(sesion_valida(S, Some(&lista), 1.0));
    }

    #[test]
    fn inicializar_crea_config_y_agentes() {
        let d = tempfile::tempdir().unwrap();
        let datos = Datos::new(&d.path().join("nuevo"));
        unsafe { std::env::set_var("CLAVE_INICIAL", "inicial-prueba") };
        inicializar(&datos).unwrap();
        let c = datos.config.get();
        assert!(clave_ok(&c, "inicial-prueba"));
        assert_eq!(c["secreto"].as_str().unwrap().len(), 64);
        assert_eq!(datos.agentes.get(), json!({}));
        // no se pisa una config existente
        let antes = std::fs::read(&datos.config.ruta).unwrap();
        inicializar(&datos).unwrap();
        assert_eq!(std::fs::read(&datos.config.ruta).unwrap(), antes);
    }

    #[test]
    fn sin_secreto_no_hay_sesion_valida() {
        // revisión Codex: con `secreto` ausente se firmaba con la clave vacía, que cualquiera conoce
        let exp = 2_000_000_000;
        let c = format!("infra_sesion={}", firmar("", exp));
        assert!(!sesion_valida("", Some(&c), 1.0));
    }
}
