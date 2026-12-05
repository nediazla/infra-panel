//! Servicios de systemd y contenedores de Docker.
use serde_json::{Value, json};
use std::path::Path;

/// Unidades de `systemctl list-units --type=service --all --no-legend --plain --no-pager`
/// cargadas y que no estén «inactive dead».
pub fn parse(salida: &str) -> Vec<Value> {
    let mut res = Vec::new();
    for linea in salida.lines() {
        let p = partir(linea, 5);
        if p.len() < 4 || p[1] != "loaded" || (p[2] == "inactive" && p[3] == "dead") {
            continue;
        }
        res.push(json!({"unidad": p[0].strip_suffix(".service").unwrap_or(p[0]),
                        "activo": p[2], "estado": p[3], "descripcion": p.get(4).copied().unwrap_or("")}));
    }
    res
}

/// Como `str.split(None, n-1)` de Python: hasta `n` trozos, el último con el resto de la línea.
fn partir(linea: &str, n: usize) -> Vec<&str> {
    let mut res = Vec::new();
    let mut resto = linea.trim_start();
    while !resto.is_empty() {
        if res.len() == n - 1 {
            res.push(resto.trim_end());
            break;
        }
        let fin = resto.find(char::is_whitespace).unwrap_or(resto.len());
        res.push(&resto[..fin]);
        resto = resto[fin..].trim_start();
    }
    res
}

pub fn leer() -> Vec<Value> {
    parse(&crate::util::cmd(&["systemctl", "list-units", "--type=service", "--all", "--no-legend", "--plain", "--no-pager"], 60))
}

/// Contenedores a partir del JSON de `/containers/json?all=1`; None si no es JSON válido.
pub fn parse_docker(json: &str) -> Option<Vec<Value>> {
    let datos: Vec<Value> = serde_json::from_str(json).ok()?;
    let texto = |v: &Value| v.as_str().unwrap_or("").to_string();
    Some(
        datos
            .iter()
            .map(|x| {
                let mut puertos: Vec<String> = x["Ports"]
                    .as_array()
                    .map(|ps| ps.iter().filter_map(|p| p["PublicPort"].as_u64()).filter(|&n| n != 0).map(|n| n.to_string()).collect())
                    .unwrap_or_default();
                puertos.sort();
                puertos.dedup();
                json!({
                    "nombre": texto(&x["Names"][0]).trim_start_matches('/'),
                    "imagen": texto(&x["Image"]),
                    "estado": texto(&x["State"]),
                    "detalle": texto(&x["Status"]),
                    "proyecto": texto(&x["Labels"]["com.docker.compose.project"]),
                    "puertos": puertos,
                })
            })
            .collect(),
    )
}

/// Pregunta al socket de Docker; None si no existe o falla.
pub fn docker(socket: &Path) -> Option<Vec<Value>> {
    use std::io::{Read, Write};
    use std::time::Duration;
    let mut s = std::os::unix::net::UnixStream::connect(socket).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(10))).ok()?;
    // HTTP/1.0: Docker contesta sin «chunked» y cierra al terminar.
    s.write_all(b"GET /containers/json?all=1 HTTP/1.0\r\nHost: localhost\r\n\r\n").ok()?;
    let mut r = Vec::new();
    s.read_to_end(&mut r).ok()?;
    let texto = String::from_utf8_lossy(&r);
    let (_, cuerpo) = texto.split_once("\r\n\r\n")?;
    parse_docker(cuerpo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servicios_filtrados() {
        let s = parse(&std::fs::read_to_string("tests/fixtures/systemctl").unwrap());
        let nombres: Vec<&str> = s.iter().map(|x| x["unidad"].as_str().unwrap()).collect();
        assert_eq!(nombres, ["cron", "ssh", "oneshot"]);
        assert_eq!(s[1], json!({"unidad": "ssh", "activo": "failed", "estado": "failed", "descripcion": "OpenBSD Secure Shell server"}));
        assert_eq!(s[2]["descripcion"], "");
    }

    #[test]
    fn servicios_salida_rara() {
        let raro = String::from_utf8_lossy(b"x\xff.service loaded active running \xfe\n\n");
        assert_eq!(parse(&raro).len(), 1);
        assert!(parse("").is_empty());
    }

    #[test]
    fn docker_campos_y_puertos() {
        let d = parse_docker(&std::fs::read_to_string("tests/fixtures/docker.json").unwrap()).unwrap();
        assert_eq!(d[0], json!({"nombre": "web", "imagen": "nginx:1", "estado": "running", "detalle": "Up 2 hours",
                                "proyecto": "sitio", "puertos": ["443", "8080"]}));
        assert_eq!(d[1]["proyecto"], "");
        assert_eq!(d[1]["puertos"], json!([]));
        assert!(parse_docker("basura").is_none());
    }

    #[test]
    fn docker_sin_socket() {
        assert!(docker(Path::new("/no/existe.sock")).is_none());
    }
}
