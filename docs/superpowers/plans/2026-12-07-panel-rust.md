# Servidor del panel en Rust — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** binario estático `infra-panel` que sustituye a `panel/servidor.py` con las mismas rutas, JSON, ficheros y esquema SQLite.

**Architecture:** traducción fiel del `.py`: estado global compartido tras `Mutex`, un hilo `std` por bucle (vigilado, se reinicia a los 10 s), servidor HTTP síncrono. Los datos dinámicos (reportes, topología) son `serde_json::Value`; la lógica (alertas, estado) se escribe como funciones puras con el reloj como parámetro para poder probarlas.

**Tech Stack:** Rust stable, objetivo `x86_64-unknown-linux-musl`; `tiny_http`, `ureq` 3 + `rustls`, `serde`/`serde_json` (`preserve_order`), `rusqlite` (`bundled`), `scrypt`, `hmac`, `sha2`, `hex`, `regex`, `rand` (o `getrandom`), `chrono` solo si hace falta para ISO-8601.

**Spec:** `docs/superpowers/specs/2026-12-07-panel-rust-design.md` (léelo entero) y la referencia de comportamiento `panel/servidor.py` + `panel/test_servidor.py`.

## Global Constraints

- Mismo contrato que `servidor.py`: rutas, códigos HTTP, claves y tipos JSON, cabeceras (`Cache-Control: no-store`, `Content-Type` por extensión según `TIPOS`, cookie `infra_sesion=<exp>.<hmac hex>; Max-Age=2592000; Path=/; HttpOnly; SameSite=Strict`).
- Constantes: `OFFLINE_S=95`, `RETENCION_DIAS=30`, `SESION_H=720`, `FALTAS_DESCONECTADO=3`, `SCRUTINY_VIEJO_S=10800`, `SMART_TEMP_AVISO=60`, `SMART_TEMP_CRITICO=70`, `VIRTUALES=("internet","wifi","vswitch")`, `UNIFI_URL=https://192.168.1.132:11443/proxy/network/integration/v1`, `UNIFI_AP="ap-unifi"`, cuerpo máximo 5 000 000 bytes.
- Variables de entorno: `DATOS` (def. `/datos`), `PUERTO` (def. 8095), `SEGURIDAD_URL` (def. `http://192.168.1.229:3100`), `SCRUTINY_URL` (def. `http://192.168.1.248:8080`), `CLAVE_INICIAL`, `WEB` (def. `<dir del binario>/../web`).
- scrypt `n=2^14, r=8, p=1`, salida 64 bytes (como `hashlib.scrypt` por defecto), en hex.
- Textos de alertas idénticos al `.py`, carácter por carácter (incluidos `°C`, `→`, `–`). Formato `{:.0f}` de Python = redondeo a entero (mitad a par).
- Perfil release: `lto = true`, `strip = true`, `panic = "abort"`, `opt-level = "s"`, `codegen-units = 1`. Sin OpenSSL ni tokio.
- No tocar producción (CT 110) hasta la Tarea 9, y solo con permiso de Nelson.

## Review Focus

1. **Reporte de agente con campos ausentes o de otro tipo** (sin `discos`, `memoria.total` 0, `gpus` con booleanos/NaN): el `.py` responde 400 o lo maneja; el Rust nunca debe hacer `panic` (con `panic = "abort"` tumbaría el servidor). → Tarea 2: tests `reporte_campos_ausentes_no_panic`, `gpu_booleano_rechazado`.
2. **Cliente lento o que corta en mitad del SSE de `/seguridad`**: no debe bloquear las demás peticiones ni dejar hilos colgados. → Tarea 7: test `cliente_cierra_sse_no_bloquea`.
3. **`topologia.json` editado a mano mientras corre** (JSON roto a medias): se conserva el último válido y no cae ningún bucle. → Tarea 1: test `json_roto_conserva_anterior`.
4. **Cookie con formatos raros** (`infra_sesion=abc`, expiración enorme que desborda, varias cookies): 401, sin panic. → Tarea 6: test `cookie_rara_401`.
5. **Ruta con `..` o barras** (`/../datos/config.json`): solo se sirve el nombre base dentro de `WEB`, como `os.path.basename`. → Tarea 7: test `estatico_sin_salir_de_web`.

---

### Task 1: Esqueleto, configuración, `Json` con recarga y SQLite

**Files:** Create `panel-rs/Cargo.toml`, `panel-rs/src/main.rs`, `panel-rs/src/ficheros.rs`, `panel-rs/src/historia.rs`.

**Interfaces — Produces:**
- `struct Json { fn new(nombre: &str, defecto: Value) -> Self; fn get(&self) -> Value; fn guardar(&self, v: &Value) -> io::Result<()> }` (interior `Mutex`, recarga si el mtime cambia aunque retroceda; si el fichero no existe, `defecto`; si el JSON está roto, conserva el último válido o `defecto`).
- `struct Datos { config, agentes, redes, topo, expuesto, ilo_cred, servicios, wazuh, registro: Json, dir: PathBuf }` con los mismos nombres de fichero y defectos que el `.py`.
- `historia::abrir(dir) -> rusqlite::Connection` (WAL, busy_timeout 30 s, esquema + migración de `watts, temp, gpu, vram, gpu_temp, gpu_w`).
- `historia::guardar_muestra(c, host, &Muestra, ts)`; `historia::historia(c, host, horas, ahora) -> Value`; `historia::panorama(c, horas, ahora) -> Value`; `historia::limpiar(c, ahora)`; `historia::historia_servicios(c, ahora) -> Value`; `historia::eventos_red(c) -> Vec<Value>`.

- [ ] **Step 1:** `cargo new panel-rs --name infra-panel`; dependencias y perfil de Global Constraints.
- [ ] **Step 2:** Portar los tests de `JsonTests` (`test_ausente_devuelve_defecto`, `test_primera_lectura`, `test_mismo_mtime_conserva_cache_sin_abrir`, `test_mtime_distinto_recarga_incluso_si_retrocede`, `test_borrado_y_reaparicion`, `test_guardar_y_recargar`) + `json_roto_conserva_anterior`, y `test_migracion_conserva_filas_indices_y_null` (crear una BD con el esquema viejo sin las 6 columnas, abrir, comprobar filas, índices y `NULL`). Ejecutar: fallan.
- [ ] **Step 3:** Implementar `ficheros.rs` e `historia.rs`. `historia` y `panorama` usan exactamente las consultas del `.py` (`ts/?*?`, `paso = max(30, horas*3600 // 240)` y `max(60, int(horas*3600 // 120))`).
- [ ] **Step 4:** Test de `historia`/`panorama` con muestras conocidas: claves, `paso`, `desde`, `hasta` iguales a lo que da el `.py` con el mismo `ahora` (generar el valor esperado ejecutando el `.py` una vez y pegarlo en el test).
- [ ] **Step 5:** `cargo test` verde. Commit `feat(panel-rs): esqueleto, ficheros con recarga e historia SQLite`.

### Task 2: Reportes de agentes y validación de GPU

**Files:** Create `panel-rs/src/reporte.rs`.

**Interfaces — Produces:** `validar_gpus(rep: &Value) -> Result<(), String>`; `muestra_de_reporte(rep: &Value, ping_ms: Option<f64>) -> Result<Muestra, String>` (cpu, mem %, disco % de `/` o el primero, rx/tx sumados, primera GPU).

- [ ] **Step 1:** Portar `GpuTests` (`test_reporte_sin_gpu`, `test_reporte_varias_gpu_historia_y_panorama`, `test_rechaza_tipos_y_numeros_invalidos_antes_de_guardar`, `test_lista_vacia`) + `reporte_campos_ausentes_no_panic` y `gpu_booleano_rechazado` (Review Focus 1). En Rust, `true` no es número: comprobar con `Value::is_number` y `as_f64().is_finite()`.
- [ ] **Step 2:** Implementar; ningún `unwrap` sobre datos del agente. Si al `.py` le faltaría un campo y daría 500, el Rust devuelve 400 `{"error":"reporte GPU inválido"}` (anotar en el commit que es la única diferencia admitida: el `.py` respondería 500 por excepción).
- [ ] **Step 3:** `cargo test` verde. Commit.

### Task 3: Alertas (agente, ping, SNMP, iLO, Scrutiny)

**Files:** Create `panel-rs/src/alertas.rs`.

**Interfaces — Produces:** `alertas_de(nodo: &Value, rep: Option<&Value>, ping: Option<&Value>, sn: Option<&Value>, ilo: Option<&Value>, sc: Option<&Value>, ahora: f64) -> Vec<Value>`; `alertas_ilo(a: &mut Vec<Value>, il: &Value)`; `alertas_scrutiny(a, sc: &Value, ahora: i64)`; `fmt0(x: f64) -> String` (redondeo mitad a par como `{:.0f}`).

- [ ] **Step 1:** Portar todos los casos de `AlertasDeTests` (16), `AlertasIloTests` (7) y los de alertas de `ScrutinyTests` (`test_disco_sano_sin_alertas`, `test_fallo_smart_es_critico`, `test_temperatura`, `test_lectura_vieja`, `test_error_y_host_sin_discos`, `test_apagado_no_alerta`) con los textos exactos.
- [ ] **Step 2:** Implementar en el mismo orden que el `.py` (el orden de las alertas es visible en la web).
- [ ] **Step 3:** `cargo test` verde. Commit.

### Task 4: SNMP, iLO, Scrutiny y UniFi (lectura y conversión)

**Files:** Create `panel-rs/src/snmp.rs`, `panel-rs/src/ilo.rs`, `panel-rs/src/scrutiny.rs`, `panel-rs/src/unifi.rs`, `panel-rs/src/tls.rs`.

**Interfaces — Produces:**
- `snmp::parsear_walk(salida: &str, oid: &str) -> BTreeMap<String,String>`; `snmp::leer(ip, comunidad, prev: Option<&Value>, walk: &dyn Fn(&str,&str,&str)->BTreeMap<..>) -> Value` (el `walk` inyectable para probar sin red; el real llama a `snmpbulkwalk -v2c -c <com> -On -Oq -Ot -t 3 -r 1 <ip> <oid>` con límite de 60 s).
- `ilo::leer(ip, cred: &Value, get: &dyn Fn(&str)->Result<Value,String>) -> Value`.
- `scrutiny::resumir(datos: &Value) -> Value`; `scrutiny::de_nodo(nodo, estado_scrutiny) -> Option<Value>`; `iso_a_ts(&str) -> Option<i64>`.
- `unifi::nombre_cliente(c: &Value) -> String`; `unifi::registrar(clientes: &[Value], reg: &Value, ahora: i64) -> (Value, Vec<EventoRed>)`.
- `tls::agente_inseguro() -> ureq::Agent` (rustls con verificador que acepta certificado y firma: necesario por la RSA de 1024 bits de la iLO .152); `tls::agente_sin_redireccion()` (mismo, `max_redirects(0)`, sin convertir 4xx/5xx en error).

- [ ] **Step 1:** Portar `MemoriaSnmpTests` (3), `NombreClienteTests` (4), `test_resumen_ignora_archivados_y_convierte_fecha`, `test_nodo_sin_scrutiny_o_sin_lectura`, `test_host_id_explicito`; test de `registrar` con los cuatro eventos (`nuevo`, `conectado`, `ip` con `"a → b"`, `desconectado` tras 3 faltas); test de `ilo::leer` con JSON Redfish de ejemplo (sacar uno real con `curl -k` desde CT 110 y redactar serie y licencia).
- [ ] **Step 2:** Implementar. Las regex (`(Gi|Te|Fa|Fo|Tw|Ap|Po)`, sufijo `\s+[0-9a-f]{2}:[0-9a-f]{2}$`, MAC completa, `MOVIL`) copiadas del `.py` con `(?i)` donde lleva `re.I`.
- [ ] **Step 3:** Prueba manual de TLS desde work: `tls::agente_inseguro()` contra `https://192.168.1.152/redfish/v1/` (espera 401 sin credenciales, **no** error de handshake) y contra UniFi `:11443`. Si rustls falla con la iLO, parar y avisar (plan B: `curl -k` como comando, con credenciales por stdin `-K -`).
- [ ] **Step 4:** `cargo test` verde. Commit.

### Task 5: Estado agregado (`/api/estado`)

**Files:** Create `panel-rs/src/estado.rs`, `panel-rs/src/global.rs`.

**Interfaces — Consumes:** Tareas 1-4. **Produces:**
- `struct Global { reportes, pings, snmp, ilo, scrutiny, unifi, serv_estado: Mutex<..>, datos: Datos }`.
- `estado(g: &Global, ahora: f64) -> Value` con exactamente las claves `ts, nodos, enlaces, redes, resumen, servicios, wazuh, expuesto`.
- `velocidad_puerto(sn: Option<&Value>, nombre: &str) -> i64`.

- [ ] **Step 1:** Portar `EstadoProxmoxTests` (11), `VistasWebTests`, `ServiciosLocalesTests` (2: sin URL no se comprueba; la comprobación no depende del enlace público).
- [ ] **Step 2:** Implementar siguiendo el `.py` paso a paso (agentes sin topología, VMs por MAC/nombre, WiFi UniFi con datos < 300 s, extensor MAC-NAT, clientes desconocidos `wifi-<mac>`, puertos del switch, ping viejo > 120 s, salud y `online`).
- [ ] **Step 3:** **Comparación con el `.py`:** script `panel-rs/tests/comparar_estado.py` que carga un `DATOS` de ejemplo (`datos-ejemplo/` + reportes, pings, snmp e ilo fijos en un JSON), llama a `servidor.estado()` con `time.time` fijado y compara con la salida de `infra-panel --estado-fijo <json> --ahora <ts>` (opción oculta solo para pruebas). Debe salir idéntico (mismo JSON normalizado).
- [ ] **Step 4:** `cargo test` y el script verdes. Commit.

### Task 6: Sesión y login

**Files:** Create `panel-rs/src/sesion.rs`.

**Interfaces — Produces:** `firmar(secreto: &str, exp: i64) -> String`; `sesion_valida(secreto: &str, cookie: Option<&str>, ahora: i64) -> bool`; `clave_ok(config: &Value, clave: &str) -> bool`; `inicializar(datos: &Datos) -> io::Result<()>`.

- [ ] **Step 1:** Tests: firma igual a la de Python para un secreto y `exp` fijos (valor sacado del `.py`); `clave_ok` acepta la clave de un `config.json` generado por el `.py` y rechaza otra; cookie caducada → false; `cookie_rara_401` (Review Focus 4: `infra_sesion=abc`, `infra_sesion=99999999999999999999.ab`, varias cookies con la buena en medio → true).
- [ ] **Step 2:** Implementar con comparación en tiempo constante. `inicializar` como el `.py` (secreto 32 bytes hex, sal 16 bytes, clave `CLAVE_INICIAL` o aleatoria de 12 bytes url-safe impresa).
- [ ] **Step 3:** `cargo test` verde. Commit.

### Task 7: Servidor HTTP, proxy de seguridad y estáticos

**Files:** Create `panel-rs/src/http.rs`, `panel-rs/src/proxy.rs`.

**Interfaces — Consumes:** `Global`, `estado`, `sesion`, `historia`, `reporte`. **Produces:** `servir(g: Arc<Global>, puerto: u16)`.

- [ ] **Step 1:** Portar `ProxySeguridadTests` (8 casos: 401 sin sesión sin llegar al origen, cuerpo y solo las cabeceras de `PASA_DE_SEGURIDAD` + `Content-Security-Policy: frame-ancestors 'self'` + `X-Content-Type-Options: nosniff`, `cache-control` con `public→private`, secreto `X-Panel-Secreto` solo si existe el fichero, `Location` sin el prefijo de `SEGURIDAD_URL`, estado del origen respetado, origen caído → 502 texto, solo `/seguridad` y `/seguridad/...`, el flujo en directo llega por trozos) usando un origen falso en un `TcpListener` local. Añadir `cliente_cierra_sse_no_bloquea` y `estatico_sin_salir_de_web` (Review Focus 2 y 5).
- [ ] **Step 2:** Implementar las rutas: POST `/api/reporte`, `/api/wazuh`, `/api/login` (0,5 s de espera), `/api/logout`; GET `/seguridad*`, `/api/versiones` (token del agente `agentes`), `/api/estado|red|servicios_historia|panorama|historia` con sesión (`horas` limitado a `24*30`), estáticos con `basename`. Un hilo por conexión (o grupo de 32) para que el SSE no bloquee.
- [ ] **Step 3:** **Prueba por HTTP compartida** `panel/test_http.py` (la misma contra los dos servidores, variable `URL` y `DATOS` temporal): login malo 403, login bueno + cookie, 401 sin sesión, reporte con token válido 200 / sin token 401 / GPU inválida 400, `/api/estado` claves, `/api/historia?host=x`, `/api/versiones` con y sin token, `/index.html`, 404. Ejecutarla contra `servidor.py` y contra el binario: las dos verdes.
- [ ] **Step 4:** Commit.

### Task 8: Bucles, `main`, build estático y despliegue

**Files:** Create `panel-rs/src/bucles.rs`; Modify `panel-rs/src/main.rs`, `deploy.yaml`; Create `panel-rs/infra-panel.service`.

**Interfaces — Consumes:** todo lo anterior.

- [ ] **Step 1:** Bucles con los mismos intervalos que el `.py`: persistir reportes 30 s (`reportes.json` atómico, carga al arrancar), ping 30 s (16 hilos; muestra solo para nodos sin agente), SNMP 60 s, iLO 60 s, Scrutiny 300 s (solo si algún nodo lo usa), UniFi 60 s (`unifi.key`; si falta, nada), servicios 60 s (8 hilos; no guarda la fila si el host es `apagable` y no responde a ping), resumen 60 s tras 90 s iniciales, limpieza cada hora (30 días; `red_evento` 365). `vigilado(nombre, f)`: registra `"{nombre} falló, se reinicia en 10 s: {error}"` y vuelve a llamar.
- [ ] **Step 2:** `main`: `inicializar`, lanzar bucles, `servir`. Opción `--estado-una-vez`: arranca, espera 100 s y escribe `estado()` en stdout.
- [ ] **Step 3:** `cargo build --release --target x86_64-unknown-linux-musl`; `file` dice «statically linked»; anotar tamaño.
- [ ] **Step 4:** Prueba local de 10 min con `DATOS=/tmp/...` copia de `datos-ejemplo` en el puerto 8096: sin errores repetidos en la salida; RSS < 15 MB (`ps -o rss`).
- [ ] **Step 5:** `deploy.yaml`: añadir a `tests` `cd panel-rs && cargo test --release` y `python3 panel/test_http.py` contra el binario; añadir el paso del binario (copiar a `/opt/infra-panel/panel/bin/infra-panel`, copia previa del binario/`servidor.py` y de `datos` en el disco externo, `systemctl restart infra-panel`). Unidad `infra-panel.service` con `ExecStart=/opt/infra-panel/panel/bin/infra-panel`, `Environment=DATOS=/opt/infra-panel/datos WEB=/opt/infra-panel/panel/web`, `User=panel`, `MemoryMax=100M`, `Restart=always`.
- [ ] **Step 6:** Commit.

### Task 9: Paralelo, revisión y cambio (con permiso de Nelson en cada paso)

- [ ] **Step 1:** En CT 110: copiar `datos` a `/opt/infra-panel/datos-rs-prueba`, arrancar el binario en 8096 como unidad temporal (`systemd-run`) con esa copia. No recibe agentes: copiar `reportes.json` fresco cada pocos minutos no hace falta; basta comparar con el `reportes.json` del momento.
- [ ] **Step 2:** Tras 5 min: comparar claves y tipos de `/api/estado` de 8095 y 8096 (script del paso 5.3 en modo «solo forma»); comprobar que SNMP (switch y router), iLO, UniFi y Scrutiny tienen datos y no error. Medir RSS.
- [ ] **Step 3:** `/codex:review` del diff de `panel-rs`; aplicar lo que proceda.
- [ ] **Step 4:** **Con el sí de Nelson:** safe-deploy (rama `main` comprobada), copia de `datos` y `servidor.py`, cambiar la unidad al binario, reiniciar. Verificar con Chromium sin ventana: sesión conservada (cookie de antes), 23 agentes en línea en < 2 min, historia sin hueco, `/seguridad` en directo. Parar y borrar la unidad temporal y `datos-rs-prueba`.
- [ ] **Step 5:** 24 h de observación (RAM, journal sin reinicios de bucles). Vuelta atrás: `ExecStart` de nuevo a `python3 servidor.py` y reiniciar.
- [ ] **Step 6:** Actualizar memoria `infra-panel`, nota de Obsidian, `COORDINACION.md` y el infra-panel (servicios/topología si muestra la versión). Retirar `servidor.py` solo cuando Nelson lo diga.
