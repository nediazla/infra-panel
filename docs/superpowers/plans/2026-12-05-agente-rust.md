# Agente del panel en Rust — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sustituir `agente/infra-agente.py` por un binario Rust estático que envía exactamente el mismo JSON.

**Architecture:** Crate binario `agente-rs/` con un módulo por fuente de datos. Toda la lógica de interpretación son funciones puras `parse_*(&str)` o lectores con raíz configurable (`raiz: &Path`, `/` en producción, carpeta `tests/fixtures/...` en pruebas). `main.rs` monta el reporte con `serde_json::Value`/structs `Serialize` y lo envía con `ureq`. Hilo aparte para actualizaciones (cada 1800 s), igual que el `.py`.

**Tech Stack:** Rust 1.100 stable, objetivo `x86_64-unknown-linux-musl`; `serde`, `serde_json`, `ureq` (sin features de TLS), `libc`.

**Spec:** `docs/superpowers/specs/2026-12-05-agente-rust-design.md`

## Global Constraints

- El JSON enviado tiene las mismas claves y tipos que el del `.py` (ver `agente/infra-agente.py`, que es la referencia de cada campo). Excepción: `agente` = `"2.0-rs"`.
- Config `/etc/infra-agente.conf` (`PANEL`, `TOKEN`, `NOMBRE`, `DESCUBRIR` opcional); POST a `PANEL + "/api/reporte"` con `Authorization: Bearer <TOKEN>`, `Content-Type: application/json`, timeout 15 s, cada 30 s.
- `DESCUBRIR` no se porta: si está, un aviso por stderr y `vecinos: null`.
- Un fallo de una fuente (GPU, Docker, pvesh, comandos) da `null`/lista vacía como en el `.py` y nunca impide enviar el resto ni hace `panic`.
- Release: `lto = true`, `strip = true`, `panic = "abort"`, `opt-level = "s"`, `codegen-units = 1`.
- Nada de despliegue a hosts sin visto bueno de Nelson; piloto solo en `vpn`.

## Review Focus

1. Punto de montaje con espacios (`\040` en `/proc/mounts`) → `punto` con espacio real, como el `.py` (test en Task 2).
2. `/sys/class/net/<if>/speed` ilegible o `-1` con carrier=1 → `velocidad` 0 o el valor, sin panic (test en Task 2).
3. Panel caído o token inválido → se registra «no se pudo enviar: …» y el bucle sigue (test en Task 5 con un puerto cerrado).
4. Socket de Docker ausente o sin permiso → `docker: null` (test en Task 3).
5. Salida de comando no UTF-8 o vacía (`pvesh`, `systemctl`) → `null`/lista vacía, sin panic (tests en Tasks 3 y 4).

---

### Task 1: Esqueleto, config, utilidades y datos fijos

**Files:**
- Create: `agente-rs/Cargo.toml`, `agente-rs/src/main.rs`, `agente-rs/src/util.rs`, `agente-rs/src/fijo.rs`, `agente-rs/tests/fixtures/` (os-release, cpuinfo, meminfo, stat de ejemplo)
- Modify: `.gitignore` (añadir `agente-rs/target/`)

**Interfaces:**
- Produces: `util::leer(ruta: &Path, defecto: &str) -> String` (trim); `util::cmd(args: &[&str], timeout_s: u64) -> String` (stdout lossy, `""` si falla o vence); `util::existe_ejecutable(nombre: &str) -> bool`; `util::leer_conf(texto: &str) -> HashMap<String,String>`; `fijo::info_fija(raiz: &Path) -> serde_json::Map` (hostname, so, kernel, cpu_modelo, nucleos, virtual, agente); `fijo::memoria(meminfo: &str) -> Value`; `fijo::Cpu { fn nuevo(raiz) ; fn uso(&mut self) -> (f64, f64) }` con `Cpu::de_campos(prev, act)` pura.

- [ ] **Step 1:** `cargo new --bin agente-rs` (paquete `infra-agente`), dependencias y perfil release de Global Constraints.
- [ ] **Step 2: Tests que fallan** en `src/util.rs` y `src/fijo.rs`: `leer_conf` ignora `#` y líneas sin `=`, recorta espacios; `memoria` con fixture da `total = MemTotal*1024`, `usada = (MemTotal-MemAvailable)*1024`, `swap_usada = (SwapTotal-SwapFree)*1024`; `Cpu::de_campos` con dos líneas `/proc/stat` conocidas da `(uso, iowait)` redondeados a 1 decimal y `(0.0, 0.0)` si dt ≤ 0; `info_fija` lee `PRETTY_NAME` y `model name` del fixture; `cmd(&["false"],5) == ""` y `cmd(&["sleep","3"],1) == ""`.
- [ ] **Step 3:** `cargo test` → FAIL.
- [ ] **Step 4:** Implementar. `cmd` con `std::process::Command` + espera con timeout (hilo o `try_wait` en bucle) y `kill` al vencer.
- [ ] **Step 5:** `cargo test` → PASS.
- [ ] **Step 6:** Commit `feat(agente-rs): esqueleto, config y datos fijos`.

### Task 2: Red, discos, temperaturas e IPs

**Files:** Create `agente-rs/src/sistema.rs`, fixtures `tests/fixtures/sys/...`, `mounts`, `net_dev`, salida de `ip -4 -o addr`.

**Interfaces:**
- Consumes: `util::leer`.
- Produces: `sistema::IFACES_IGNORADAS` (mismo prefijo que el `.py`: `lo|veth|tap|fwbr|fwpr|fwln|docker|br-|virbr|vnet|wg`, sin crate regex: `starts_with` sobre la lista); `sistema::Red { fn nuevo(raiz) ; fn tasas(&mut self) -> Vec<Value> }` (nombre, rx, tx, estado, velocidad, mac); `sistema::discos(mounts: &str) -> Vec<Value>` (usa `libc::statvfs`; filtra FS_REALES, duplicados, `/snap`, `/var/lib/docker`, `/boot/efi`, < 1 GiB); `sistema::temperaturas(raiz) -> Vec<Value>` (máximo por `name`, 0 < t < 150, redondeo 1 decimal); `sistema::parse_ips(salida: &str) -> Vec<Value>` (incluye `wg*`).

- [ ] **Step 1: Tests que fallan:** `parse_net_dev` ignora `lo`/`veth*` y toma columnas 0 y 8; `tasas` nunca negativa; `discos` con fixture de mounts filtra `tmpfs`, `/snap/x`, el mismo dispositivo dos veces, y convierte `/mnt/mi\040disco` a `/mnt/mi disco` (filtrado de tamaño se prueba con una función `filtrar_montajes(mounts) -> Vec<(dev,punto,tipo)>` aparte); `temperaturas` con dos `temp*_input` del mismo hwmon devuelve el máximo y descarta 0 y 200000; `velocidad` 0 si carrier≠1 o speed no numérico; `parse_ips` incluye `wg0` y excluye `docker0`.
- [ ] **Step 2:** `cargo test` → FAIL. **Step 3:** Implementar. **Step 4:** `cargo test` → PASS.
- [ ] **Step 5:** Commit `feat(agente-rs): red, discos, temperaturas e ips`.

### Task 3: Servicios, Docker y GPUs

**Files:** Create `agente-rs/src/servicios.rs`, `agente-rs/src/docker.rs`, `agente-rs/src/gpu.rs`, fixtures (salida de systemctl, JSON de `/containers/json`, sysfs AMD falso, CSV de nvidia-smi).

**Interfaces:**
- Produces: `servicios::parse(salida: &str) -> Vec<Value>` (unidad sin `.service`, activo, estado, descripcion; omite no `loaded` y `inactive dead`); `docker::parse(json: &str) -> Option<Vec<Value>>` (nombre sin `/`, imagen, estado, detalle, proyecto, puertos = lista ordenada y sin repetir de `PublicPort` como **strings**); `docker::leer(socket: &Path) -> Option<Vec<Value>>` (UnixStream, `GET /containers/json?all=1 HTTP/1.0`, timeout 10 s, cuerpo tras `\r\n\r\n`); `gpu::parse_nvidia(csv: &str) -> Option<Vec<Value>>` (campos nombre, util, vram_usada, vram_total, temp, watts, limite_w; números f64; nombre entre comillas con coma soportado; `None` si alguna fila no tiene 7 campos o hay NaN/inf); `gpu::amd(raiz) -> Vec<Value>`; `gpu::gpus(raiz) -> Option<Vec<Value>>` (nvidia ++ amd, `None` si vacío).

- [ ] **Step 1: Tests que fallan:** portar los casos de `agente/test_agente.py` (sin nvidia → None; dos GPU incluida `"GPU, segunda"`; fila corta → None); `docker::leer` con ruta inexistente → `None`; `docker::parse("basura")` → `None`; puertos `[8080, 8080, 443]` → `["443","8080"]`; `servicios::parse` con línea `inactive dead` omitida y salida no UTF-8 (pasada por `from_utf8_lossy`) sin panic; `gpu::amd` con fixture vendor `0x1002` da `vram_usada` en MiB con 1 decimal y vendor distinto → vacío.
- [ ] **Step 2:** FAIL. **Step 3:** Implementar (CSV de nvidia a mano: comillas dobles y `skipinitialspace`). **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(agente-rs): servicios, docker y gpus`.

### Task 4: Proxmox y actualizaciones

**Files:** Create `agente-rs/src/proxmox.rs`, `agente-rs/src/actualizaciones.rs`, fixtures (JSON de `pvesh get /cluster/resources`, salida de `qm config`, `apt-get -s dist-upgrade`, `checkupdates`).

**Interfaces:**
- Produces: `proxmox::parse(recursos: &str, nodo: &str, config_de: impl Fn(&str, u64) -> String, version: &str) -> Option<Value>` (`{vms, almacenamiento, version}`; campos de VM y storage idénticos al `.py`, `cpu` = 100·cpu redondeado a 1 decimal, `macs` en minúscula, `arranque` = contiene `onboot: 1`); `proxmox::leer() -> Option<Value>` (None sin `pvesh`; versión cacheada en `OnceLock`); `actualizaciones::Estado` serializable `{pendientes: Option<u64>, seguridad: Option<u64>, paquetes: Vec<String>, reinicio: bool, revisado: u64}`; `actualizaciones::parse_apt(salida) -> (Vec<String>, u64)`; `parse_checkupdates(salida) -> Vec<String>`; `actualizaciones::bucle(estado: Arc<Mutex<Estado>>)` (cada 1800 s; reinicio = `/var/run/reboot-required` en apt, falta `/usr/lib/modules/<kernel>` en pacman).

- [ ] **Step 1: Tests que fallan:** `parse` ignora VMs de otro nodo; `macs` de `net0: virtio=BC:24:11:AA:BB:CC,bridge=vmbr0` → `["bc:24:11:aa:bb:cc"]`; recursos `""` o no JSON → `None`; `parse_apt` cuenta solo líneas `Inst ` y las que contienen `security` (sin mayúsculas); estado inicial serializa `pendientes: null`, `seguridad: null`.
- [ ] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(agente-rs): proxmox y actualizaciones`.

### Task 5: Bucle principal, envío y build estático

**Files:** Modify `agente-rs/src/main.rs`; Create `agente-rs/comparar.py` (muestra diferencias de claves/tipos entre dos JSON).

**Interfaces:**
- Consumes: todo lo anterior.
- Produces: `fn reporte(...) -> Value` con las claves del `.py` en este orden lógico: `info_fija` + `nombre, ts, uptime, cpu, iowait, carga, memoria, discos, red, ips, temperaturas, servicios, docker, proxmox, actualizaciones, vecinos` y `gpus` solo si no es `None`; `fn enviar(url, token, cuerpo) -> Result<(), String>`; CLI `infra-agente [--una-vez] [--conf RUTA]` (`--una-vez` espera 2 s para medir CPU/red, imprime el JSON y sale 0). `proxmox` se refresca cada 60 s; `carga` con `libc::getloadavg` redondeada a 2 decimales.

- [ ] **Step 1: Tests que fallan:** `reporte` contiene exactamente el conjunto de claves de un JSON de referencia guardado en `tests/fixtures/reporte_py.json` (generado una vez con el `.py`); `enviar` a `http://127.0.0.1:9/` devuelve `Err` sin panic.
- [ ] **Step 2:** FAIL. **Step 3:** Implementar. **Step 4:** PASS.
- [ ] **Step 5:** `cargo build --release --target x86_64-unknown-linux-musl`; `file target/.../infra-agente` dice «statically linked»; anotar el tamaño.
- [ ] **Step 6:** En work: `sudo ./infra-agente --una-vez > /tmp/rs.json` y el mismo reporte del `.py` (importar el módulo y montar el dict sin enviar) → `python3 comparar.py py.json rs.json` sin diferencias salvo `agente`. Repetir en un Proxmox y un LXC copiando el binario a `/tmp` (solo lectura, sin tocar el servicio).
- [ ] **Step 7:** Commit `feat(agente-rs): bucle principal, envío y comparación`.

### Task 6: Instalador y alta

**Files:** Modify `agente/instalar.sh`, `alta.sh`, `README.md` (sección del agente).

**Interfaces:** `instalar.sh <nombre> <token> <panel>` igual que hoy. Si existe `$DIR/infra-agente` (binario) y `AGENTE` ≠ `py`: lo instala en `/usr/local/lib/infra-agente/infra-agente` con `ExecStart` directo, `MemoryMax=64M`; si no, el `.py` como hoy (sin cambiar su unidad). `alta.sh` copia `agente-rs/target/x86_64-unknown-linux-musl/release/infra-agente` si existe, si no el `.py`.

- [ ] **Step 1:** Añadir `DRY=1` a `instalar.sh` (imprime qué instalaría y la unidad, sin tocar nada). Comprobar con `bash -n` ambos scripts y `DRY=1 bash agente/instalar.sh x y z` con y sin binario y con `AGENTE=py`: elige el fichero correcto en los tres casos.
- [ ] **Step 2:** Commit `feat(agente): instalar binario Rust con vuelta atrás al .py`.

### Task 7: Revisión y piloto (con permiso de Nelson)

- [ ] **Step 1:** `/codex:review` de la rama; corregir lo que proceda.
- [ ] **Step 2:** Pedir permiso a Nelson para el piloto en `vpn`. Con permiso: `./alta.sh vpn`; comprobar `systemctl is-active infra-agente`, `MemoryCurrent` y que el panel muestra el host al día (`/api/estado`).
- [ ] **Step 3:** A las 24 h: sin huecos en la historia de `vpn`, RAM medida. Informe a Nelson con antes/después y propuesta de tandas.
- [ ] **Step 4:** Actualizar memoria `infra-panel`, README, COORDINACION.md y la nota del vault.
