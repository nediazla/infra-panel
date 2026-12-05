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
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    let Some((prog, resto)) = args.split_first() else { return String::new() };
    // Grupo de procesos propio: al vencer el plazo se mata también a los descendientes.
    let Ok(mut hijo) = Command::new(prog)
        .args(resto)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
    else {
        return String::new();
    };
    let pid = hijo.id() as i32;
    let Some(mut salida) = hijo.stdout.take() else { return String::new() };
    // La salida se lee en otro hilo (hasta 16 MiB) y llega por un canal con plazo:
    // un descendiente que herede la tubería no puede bloquear el agente.
    let (tx, rx) = mpsc::channel();
    let lanzado = std::thread::Builder::new().spawn(move || {
        let mut b = Vec::new();
        let _ = (&mut salida).take(16 << 20).read_to_end(&mut b);
        let _ = tx.send(b);
    });
    let limite = Instant::now() + Duration::from_secs(timeout_s);
    let leido = lanzado.ok().and_then(|_| rx.recv_timeout(limite.saturating_duration_since(Instant::now())).ok());
    // El proceso ya cerró la salida (o se acabó el plazo): esperar lo que quede del plazo a que termine.
    let mut terminado = false;
    while Instant::now() < limite || leido.is_some() {
        match hijo.try_wait() {
            Ok(Some(_)) => { terminado = true; break; }
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(20)),
            _ => break,
        }
    }
    if !terminado || leido.is_none() {
        unsafe { libc::kill(-pid, libc::SIGKILL) };
        // Recoger el proceso sin bloquear el agente (podría estar en E/S ininterrumpible).
        let _ = std::thread::Builder::new().spawn(move || { let _ = hijo.wait(); });
        return String::new();
    }
    String::from_utf8_lossy(&leido.unwrap_or_default()).into_owned()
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
    fn cmd_no_espera_a_los_nietos() {
        // sh termina enseguida, pero «sleep» hereda la tubería: no hay que esperar a que acabe.
        let t = std::time::Instant::now();
        let _ = cmd(&["sh", "-c", "sleep 5 & echo hola"], 1);
        assert!(t.elapsed().as_secs_f64() < 2.5, "tardó {:?}", t.elapsed());
    }

    #[test]
    fn ejecutable_en_path() {
        assert!(existe_ejecutable("sh"));
        assert!(!existe_ejecutable("no-existe-este-comando"));
    }
}
