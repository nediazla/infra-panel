//! Clientes HTTP: el normal (Scrutiny, proxy) y los «sin verificar» (iLO, UniFi, servicios), como el `.py`.

use std::time::Duration;
use ureq::Agent;
use ureq::tls::TlsConfig;

/// ring como proveedor criptográfico (aws-lc no compila en estático con musl sin su toolchain C).
#[allow(deprecated)]
fn tls() -> ureq::tls::TlsConfigBuilder {
    TlsConfig::builder().unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
}

fn base(timeout_s: u64, verificar: bool, redirecciones: u32, status_error: bool) -> Agent {
    let mut c = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_s)))
        .max_redirects(redirecciones)
        .http_status_as_error(status_error)
        .user_agent("infra-panel")
        // una conexión nueva por petición, como urllib: la iLO 4 cierra la conexión tras cada respuesta
        // y reutilizarla daba «Peer disconnected» en una de cada dos lecturas
        .max_idle_connections(0)
        .max_idle_connections_per_host(0);
    c = c.tls_config(tls().build());
    if !verificar {
        // Certificados autofirmados (iLO, UniFi, servicios internos). Además la iLO .152 firma con RSA de
        // 1024 bits, que rustls rechaza: sin verificar el certificado, comprobar la firma no protege de nada,
        // así que esto equivale al CERT_NONE del `.py`.
        c = c.tls_config(tls().disable_verification(true).build());
    }
    c.build().into()
}

/// GET que devuelve JSON (error si el código no es 2xx).
pub fn get_json(agente: &Agent, url: &str, cabeceras: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let mut r = agente.get(url);
    for (k, v) in cabeceras {
        r = r.header(*k, *v);
    }
    let mut resp = r.call().map_err(|e| e.to_string())?;
    let t = resp.body_mut().with_config().limit(50 * 1024 * 1024).read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&t).map_err(|e| e.to_string())
}

pub fn sin_verificar(timeout_s: u64) -> Agent {
    base(timeout_s, false, 10, true)
}

/// Para comprobar servicios: no sigue redirecciones y no convierte 4xx/5xx en error.
pub fn sin_redireccion(timeout_s: u64) -> Agent {
    base(timeout_s, false, 0, false)
}

pub fn normal(timeout_s: u64) -> Agent {
    base(timeout_s, true, 10, true)
}
