//! Servidor del infra-panel: traducción fiel de `panel/servidor.py`.
mod correo;
mod gestion;

mod ficheros;
mod historia;
mod reporte;
mod alertas;
mod py;
mod scrutiny;
mod snmp;
mod ilo;
mod unifi;
mod red_http;
mod global;
mod estado;
mod servicios;
mod sesion;
mod http;
mod proxy;
mod bucles;
#[cfg(test)]
mod http_tests;

use std::path::PathBuf;

fn env(k: &str, defecto: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| defecto.to_string())
}

fn global_desde_entorno() -> global::Global {
    let datos = PathBuf::from(env("DATOS", "/datos"));
    let web = std::env::var("WEB").map(PathBuf::from).unwrap_or_else(|_| {
        let exe = std::env::current_exe().unwrap_or_default();
        exe.parent().and_then(|p| p.parent()).map(|p| p.join("web")).unwrap_or_else(|| PathBuf::from("web"))
    });
    let config = ficheros::Datos::new(&datos).config.get();
    global::Global::new(
        &datos,
        &web,
        &env("SEGURIDAD_URL", config["seguridad_url"].as_str().unwrap_or("http://192.168.1.229:3100")),
        &env("SCRUTINY_URL", config["scrutiny_url"].as_str().unwrap_or("http://192.168.1.248:8080")),
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opcion = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    if let Some(nombre) = opcion("--preparar") {
        if let Err(e) = gestion::preparar(&global_desde_entorno().datos, &nombre) {
            eprintln!("{e}"); std::process::exit(1);
        }
        return;
    }
    if let Some(fijo) = opcion("--estado-fijo") {
        // solo para pruebas: estado() con un estado en memoria fijo y un reloj fijo
        let g = global_desde_entorno();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(fijo).expect("leer fijo")).expect("JSON fijo");
        g.cargar_fijo(&v);
        let ahora: f64 = opcion("--ahora").and_then(|a| a.parse().ok()).unwrap_or(0.0);
        println!("{}", estado::estado(&g, ahora));
        return;
    }
    let g = std::sync::Arc::new(global_desde_entorno());
    if let Err(e) = sesion::inicializar(&g.datos) {
        eprintln!("no se pudo preparar {}: {e}", g.datos.dir.display());
        std::process::exit(1);
    }
    // esquema y migración de la historia antes de que la usen los bucles y las peticiones
    if let Err(e) = historia::abrir(&g.datos.dir) {
        eprintln!("historia.sqlite: {e}");
        std::process::exit(1);
    }
    bucles::arrancar_todos(&g);
    if args.iter().any(|a| a == "--estado-una-vez") {
        // para comparar sin navegador: una vuelta de los bucles y el estado por stdout
        std::thread::sleep(std::time::Duration::from_secs(100));
        println!("{}", estado::estado(&g, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()));
        return;
    }
    let puerto: u16 = env("PUERTO", "8095").parse().unwrap_or(8095);
    let l = match std::net::TcpListener::bind(("0.0.0.0", puerto)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("no se pudo escuchar en :{puerto}: {e}");
            std::process::exit(1);
        }
    };
    println!("panel en :{puerto}");
    http::servir_en(l, g);
}
