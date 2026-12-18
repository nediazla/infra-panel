//! Ficheros JSON del directorio de datos con recarga por mtime (la clase `Json` del `.py`).

use serde_json::Value;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

struct Cache {
    mtime: Option<SystemTime>,
    datos: Option<Value>,
    /// mtime del último fallo avisado (para no repetir el aviso cada vez que se lee)
    avisado: Option<SystemTime>,
}

pub struct Json {
    pub ruta: PathBuf,
    defecto: Value,
    cache: Mutex<Cache>,
}

impl Json {
    pub fn new(dir: &Path, nombre: &str, defecto: Value) -> Self {
        Json { ruta: dir.join(nombre), defecto, cache: Mutex::new(Cache { mtime: None, datos: None, avisado: None }) }
    }

    /// Contenido actual. Si el mtime cambió (aunque retroceda) se relee; si el fichero no existe, el defecto.
    /// Un JSON roto a medias (editado a mano) conserva lo último válido en vez de tumbar a quien lo lee.
    pub fn get(&self) -> Value {
        let Ok(m) = fs::metadata(&self.ruta).and_then(|m| m.modified()) else {
            return self.defecto.clone();
        };
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if c.mtime != Some(m) {
            let leido = fs::read(&self.ruta).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()));
            match leido {
                Ok(v) => {
                    c.datos = Some(v);
                    c.mtime = Some(m);
                }
                Err(e) if c.avisado != Some(m) => {
                    eprintln!("{}: no se puede leer ({e}); se usa la versión anterior", self.ruta.display());
                    c.avisado = Some(m);
                }
                Err(_) => {}
            }
        }
        c.datos.clone().unwrap_or_else(|| self.defecto.clone())
    }

    /// Escritura atómica: `.tmp` + rename, con sangría 1 como `json.dump(indent=1)`.
    pub fn guardar(&self, datos: &Value) -> io::Result<()> {
        escribir_atomico(&self.ruta, &a_json_sangrado(datos))
    }
}

pub fn escribir_atomico(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut tmp = ruta.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}.{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let tmp = PathBuf::from(tmp);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(contenido)?;
    }
    fs::rename(&tmp, ruta)
}

fn a_json_sangrado(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut out, fmt);
    serde::Serialize::serialize(v, &mut ser).expect("serializar JSON");
    out
}

/// Todos los ficheros de configuración y datos del panel.
pub struct Datos {
    pub dir: PathBuf,
    pub config: Json,
    pub agentes: Json,
    pub redes: Json,
    pub topo: Json,
    pub expuesto: Json,
    pub ilo_cred: Json,
    pub servicios: Json,
    pub wazuh: Json,
    /// vulnerabilidades y paquetes por equipo (Wazuh, cada hora): solo se sirve de equipo en equipo
    pub wazuh_detalle: Json,
    pub registro: Json,
}

impl Datos {
    pub fn new(dir: &Path) -> Self {
        use serde_json::json;
        Datos {
            dir: dir.to_path_buf(),
            config: Json::new(dir, "config.json", json!({})),
            agentes: Json::new(dir, "agentes.json", json!({})),
            redes: Json::new(dir, "redes.json", json!([])),
            topo: Json::new(dir, "topologia.json", json!({"nodos": [], "enlaces": []})),
            expuesto: Json::new(dir, "expuesto.json", json!({"entradas": []})),
            ilo_cred: Json::new(dir, "ilo.json", json!({})),
            servicios: Json::new(dir, "servicios.json", json!({"grupos": []})),
            wazuh: Json::new(dir, "wazuh_resumen.json", Value::Null),
            wazuh_detalle: Json::new(dir, "wazuh_detalle.json", json!({})),
            registro: Json::new(dir, "dispositivos.json", json!({})),
        }
    }

    /// Nodos de la topología (lista vacía si falta o no es una lista).
    pub fn nodos(&self) -> Vec<Value> {
        self.topo.get().get("nodos").and_then(|n| n.as_array()).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{Duration, UNIX_EPOCH};

    fn preparar() -> (tempfile::TempDir, Json) {
        let d = tempfile::tempdir().unwrap();
        let j = Json::new(d.path(), "ejemplo.json", json!({"defecto": true}));
        (d, j)
    }

    fn escribir(j: &Json, datos: &str, mtime: u64) {
        fs::write(&j.ruta, datos).unwrap();
        let f = fs::File::options().write(true).open(&j.ruta).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime)).unwrap();
    }

    #[test]
    fn ausente_devuelve_defecto() {
        let (_d, j) = preparar();
        assert_eq!(j.get(), json!({"defecto": true}));
    }

    #[test]
    fn primera_lectura() {
        let (_d, j) = preparar();
        escribir(&j, r#"{"version": 1}"#, 1000);
        assert_eq!(j.get(), json!({"version": 1}));
    }

    #[test]
    fn mismo_mtime_conserva_cache_sin_abrir() {
        let (_d, j) = preparar();
        escribir(&j, r#"{"version": 1}"#, 1000);
        j.get();
        escribir(&j, r#"{"version": 2}"#, 1000);
        assert_eq!(j.get(), json!({"version": 1}));
    }

    #[test]
    fn mtime_distinto_recarga_incluso_si_retrocede() {
        let (_d, j) = preparar();
        escribir(&j, r#"{"version": 1}"#, 1000);
        j.get();
        escribir(&j, r#"{"version": 2}"#, 2000);
        assert_eq!(j.get(), json!({"version": 2}));
        escribir(&j, r#"{"version": 3}"#, 1500);
        assert_eq!(j.get(), json!({"version": 3}));
    }

    #[test]
    fn borrado_y_reaparicion() {
        let (_d, j) = preparar();
        escribir(&j, r#"{"version": 1}"#, 1000);
        j.get();
        fs::remove_file(&j.ruta).unwrap();
        assert_eq!(j.get(), json!({"defecto": true}));
        escribir(&j, r#"{"version": 2}"#, 2000);
        assert_eq!(j.get(), json!({"version": 2}));
    }

    #[test]
    fn guardar_y_recargar() {
        let (_d, j) = preparar();
        escribir(&j, r#"{"version": 1}"#, 1000);
        j.get();
        j.guardar(&json!({"nombre": "ejemplo español"})).unwrap();
        let f = fs::File::options().write(true).open(&j.ruta).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(2000)).unwrap();
        let mut tmp = j.ruta.as_os_str().to_owned();
        tmp.push(".tmp");
        assert!(!PathBuf::from(tmp).exists());
        assert_eq!(j.get(), json!({"nombre": "ejemplo español"}));
    }

    #[test]
    fn json_roto_conserva_anterior() {
        let (_d, j) = preparar();
        escribir(&j, r#"{"version": 1}"#, 1000);
        j.get();
        escribir(&j, r#"{"version": 2,"#, 2000);
        assert_eq!(j.get(), json!({"version": 1}));
        // roto desde el principio: defecto
        let (_d2, k) = preparar();
        escribir(&k, "{", 1000);
        assert_eq!(k.get(), json!({"defecto": true}));
    }
}
