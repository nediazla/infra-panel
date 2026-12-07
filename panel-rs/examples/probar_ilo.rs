// Reproduce la lectura de la iLO (4 GET seguidos con el mismo agente): cargo run --example probar_ilo -- IP USUARIO CLAVE
#[path = "../src/red_http.rs"]
mod red_http;
fn main() {
    use base64::Engine;
    let a: Vec<String> = std::env::args().collect();
    let agente = red_http::sin_verificar(30);
    let auth = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", a[2], a[3])));
    for r in ["/redfish/v1/Systems/1/", "/redfish/v1/Chassis/1/Power/", "/redfish/v1/Chassis/1/Thermal/", "/redfish/v1/Managers/1/"] {
        match red_http::get_json(&agente, &format!("https://{}{r}", a[1]), &[("Authorization", &auth)]) {
            Ok(v) => println!("{r} OK {} claves", v.as_object().map(|o| o.len()).unwrap_or(0)),
            Err(e) => println!("{r} ERROR {e}"),
        }
    }
}
