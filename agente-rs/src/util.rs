//! Utilidades comunes: leer ficheros, ejecutar comandos con tiempo límite y leer la config.
use std::collections::HashMap;
use std::path::Path;

/// Lee un fichero y lo devuelve sin espacios a los lados; `defecto` si no se puede leer.
pub fn leer(ruta: &Path, defecto: &str) -> String {
    match std::fs::read(ruta) {
        Ok(b) => String::from_utf8_lossy(&b).trim().to_string(),
        Err(_) => defecto.to_string(),
    }
}

/// Ejecuta un comando y devuelve su salida estándar; "" si falla, no existe o vence el tiempo.
pub fn cmd(args: &[&str], timeout_s: u64) -> String {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let Some((prog, resto)) = args.split_first() else { return String::new() };
    let Ok(mut hijo) = Command::new(prog)
        .args(resto)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return String::new();
    };
    // La salida se lee en otro hilo para que un proceso que escribe mucho no se bloquee.
    let mut salida = hijo.stdout.take().unwrap();
    let lector = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = salida.read_to_end(&mut b);
        b
    });
    let limite = Instant::now() + Duration::from_secs(timeout_s);
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return String::new();
            }
        }
    }
    let b = lector.join().unwrap_or_default();
    String::from_utf8_lossy(&b).into_owned()
}

/// ¿Hay un ejecutable con ese nombre en el PATH?
pub fn existe_ejecutable(nombre: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    std::env::split_paths(&path).any(|d| {
        std::fs::metadata(d.join(nombre)).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    })
}

/// Interpreta `/etc/infra-agente.conf` (CLAVE=valor; ignora comentarios y líneas sin `=`).
pub fn leer_conf(texto: &str) -> HashMap<String, String> {
    texto
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// Redondea a `decimales` cifras, como `round()` de Python en los casos habituales.
pub fn redondear(x: f64, decimales: i32) -> f64 {
    let f = 10f64.powi(decimales);
    (x * f).round() / f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conf_ignora_comentarios_y_recorta() {
        let c = leer_conf("# comentario\nPANEL = http://x:8095 \nbasura\nTOKEN=a=b\n");
        assert_eq!(c.len(), 2);
        assert_eq!(c["PANEL"], "http://x:8095");
        assert_eq!(c["TOKEN"], "a=b");
    }

    #[test]
    fn leer_inexistente_da_defecto() {
        assert_eq!(leer(Path::new("/no/existe"), "?"), "?");
        assert_eq!(leer(Path::new("tests/fixtures/raiz1/proc/uptime"), ""), "12345.67 1000.00");
    }

    #[test]
    fn cmd_falla_o_vence_da_vacio() {
        assert_eq!(cmd(&["false"], 5), "");
        assert_eq!(cmd(&["no-existe-este-comando"], 5), "");
        let t = std::time::Instant::now();
        assert_eq!(cmd(&["sleep", "3"], 1), "");
        assert!(t.elapsed().as_secs_f64() < 2.5);
        assert_eq!(cmd(&["echo", "hola"], 5), "hola\n");
    }

    #[test]
    fn ejecutable_en_path() {
        assert!(existe_ejecutable("sh"));
        assert!(!existe_ejecutable("no-existe-este-comando"));
    }
}
