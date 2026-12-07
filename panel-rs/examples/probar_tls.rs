// Prueba manual: cargo run --example probar_tls -- URL...  (misma configuración que red_http::sin_redireccion)
#[path = "../src/red_http.rs"]
mod red_http;
fn main() {
    let a = red_http::sin_redireccion(10);
    for url in std::env::args().skip(1) {
        match a.get(&url).call() {
            Ok(r) => println!("{url} -> {}", r.status()),
            Err(e) => println!("{url} -> ERROR {e}"),
        }
    }
}
