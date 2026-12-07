# Servidor del panel en Rust — diseño (2026-12-07)

## Por qué
Segunda pieza después del agente (`agente-rs`, 2026-12-05). Nelson quiere lo mismo para el servidor:
menos RAM, no depender de Python y otro ejemplo real para la clase de Rust de nd2tech.
Hoy `panel/servidor.py` (1041 líneas) ocupa ~71 MB en CT 110 (`panel`, Debian 13, 192.168.1.150:8095).
La ganancia es menor que con el agente (un solo proceso, no 23); el riesgo es mayor porque es el panel de uso diario.

## Objetivos
- Un binario estático (`x86_64-unknown-linux-musl`) que **sustituya a `servidor.py` sin que la web ni los agentes noten nada**:
  mismas rutas, mismos códigos HTTP, mismo JSON (mismas claves y tipos) y mismas cabeceras relevantes.
- Mismos datos en `DATOS` (`/opt/infra-panel/datos`): `config.json`, `agentes.json`, `topologia.json`, `redes.json`,
  `expuesto.json`, `ilo.json`, `servicios.json`, `wazuh_resumen.json`, `dispositivos.json`, `reportes.json`, `unifi.key`,
  `seguridad-secreto` e `historia.sqlite` con **el mismo esquema** (incluida la migración de columnas `watts…gpu_w`).
- La clave actual (scrypt n=2^14, r=8, p=1) y las cookies `infra_sesion` firmadas con HMAC-SHA256 siguen siendo válidas: Nelson no tiene que volver a entrar.
- Mismas variables de entorno: `DATOS`, `PUERTO`, `SEGURIDAD_URL`, `SCRUTINY_URL`, `CLAVE_INICIAL`, y `WEB` (nueva, opcional: carpeta de la web; por defecto `../web` junto al binario, como el `.py`).
- RAM objetivo: menos de 15 MB en régimen normal.
- Vuelta atrás en un paso: `servidor.py` sigue instalado unos días y el servicio vuelve a él cambiando una línea.

## No objetivos
- No se cambia la web (`panel/web`), los agentes ni el formato de ningún fichero.
- No se añaden funciones ni rutas nuevas, ni se arreglan rarezas del `.py` (si algo parece un error, se anota y se decide después).
- No se toca `agente/expuesto.py` ni `exportar-diagrama` (siguen en Python; no corren como servicio).

## Anti-objetivos (fracaso aunque funcione)
- Que Nelson pierda la sesión, la historia (30 días) o el registro de la red al cambiar.
- Que se corte el canal en directo de `/seguridad` o deje de exigir sesión.
- Que un bucle que falla (SNMP, iLO, UniFi…) tumbe el servidor o los demás bucles.
- Cambiar al Rust sin haberlo tenido funcionando en paralelo contra los datos reales.

## Opciones consideradas
1. **Traducción fiel, binario estático, mismas librerías ligeras que el agente — ELEGIDA** (Nelson, 2026-12-07).
2. Traducción con framework asíncrono (axum + tokio): descartada; más dependencias y RAM para 23 agentes y un usuario, y peor como ejemplo de clase.
3. Rehacer el panel con mejoras a la vez: descartada; mezcla dos cambios y no hay forma de comparar con el `.py`.

## Cómo (decisiones de Claude, corregibles)
- Código en `infra-panel/panel-rs/` (crate `infra-panel`). Perfil release como el agente (`lto`, `strip`, `panic = "abort"`, `opt-level = "s"`).
- **Concurrencia como el `.py`:** hilos de `std`. Un hilo por bucle (persistir, ping, snmp, ilo, scrutiny, unifi, servicios, resumen, limpiar), cada uno envuelto en un «vigilado» que registra el error y lo vuelve a arrancar a los 10 s. Ping y servicios usan un pequeño grupo de hilos (16 y 8), como hoy.
- **HTTP servidor:** `tiny_http` (síncrono, un hilo por petición o grupo de hilos). El proxy de `/seguridad` pasa el cuerpo por trozos sin acumularlo (SSE), con `Connection: close`.
- **HTTP cliente:** `ureq` con `rustls` (sin OpenSSL, para que el binario sea estático).
  - Verificación de certificado desactivada para iLO, UniFi y servicios, igual que el `.py` (`CERT_NONE`).
  - La iLO (192.168.1.152) negocia TLS 1.2 ECDHE-RSA-AES128-GCM pero su clave es **RSA de 1024 bits**, que `rustls` rechaza al verificar la firma. Se usa un verificador que acepta certificado y firma sin comprobarlos. Sin verificar el certificado, comprobar la firma no protege de nada, así que equivale a lo que hace hoy el `.py`. Solo se usa para esos destinos.
  - Comprobación de servicios **sin seguir redirecciones**; cualquier código HTTP < 500 = ok.
- **JSON:** `serde_json` con `preserve_order` (mismo orden de claves que Python, ayuda al comparar). Los reportes de los agentes, la topología y los demás ficheros se manejan como `serde_json::Value` (son dinámicos); los tipos propios solo donde el `.py` construye estructuras (alertas, estado, historia).
- **Números:** se respetan los tipos que produce Python (enteros donde hay `int()`/`round()` sin decimales, reales donde hay división), y `NaN`/`inf` nunca salen al JSON.
- **SQLite:** `rusqlite` con `bundled`; mismo esquema, `PRAGMA journal_mode=WAL`, `busy_timeout` 30 s, mismas consultas (`ts/?*?`, `AVG`, `GROUP BY`).
- **Ficheros con recarga por mtime** (`Json` del `.py`): misma semántica (si cambia el mtime, aunque retroceda, se recarga; si no existe, valor por defecto) y escritura atómica con `.tmp` + `rename`.
- **Comandos externos como hoy:** `ping -c 1 -W 1` y `snmpbulkwalk` (con `timeout` de 60 s). El TCP de respaldo del ping, con `TcpStream::connect_timeout` 1,5 s.
- **Login:** espera de 0,5 s antes de responder, igual que el `.py`. `scrypt` y `hmac`/`sha2` de RustCrypto; comparación en tiempo constante (`subtle` o `hmac::verify`).
- **Primer arranque sin `config.json`:** igual que el `.py` (crea secreto, sal y clave; imprime la clave inicial).
- **Registro:** líneas en stdout/stderr como el `.py` (van al journal).
- Opción `--estado-una-vez`: arranca con los datos de `DATOS`, espera a una vuelta de los bucles e imprime `/api/estado` (para comparar sin navegador).

## Verificación
1. **Pruebas unitarias en Rust** que porten los 72 casos de `test_servidor.py` (alertas, iLO, Scrutiny, SNMP, UniFi, GPU, `Json`, migración SQLite, proxy de seguridad con origen falso), con el reloj inyectable. Las redacta Codex a partir del `.py` y sus tests; Claude las revisa.
2. **Prueba por HTTP compartida** (script nuevo en `panel/`, en Python o Node) que se ejecuta **contra los dos servidores** con un `DATOS` de ejemplo: login, 401 sin sesión, `/api/reporte` con token válido/erróneo/GPU inválida, `/api/estado`, `/api/historia`, `/api/panorama`, `/api/red`, `/api/versiones`, ficheros estáticos y 404.
3. **En paralelo en el panel:** el binario en el puerto 8096 con una **copia** de `DATOS` (nunca sobre los datos reales mientras corre el `.py`), sin recibir agentes; comparar claves y tipos de `/api/estado` y comprobar SNMP, iLO, UniFi y Scrutiny reales. Medir RAM.
4. Revisión de Codex (`/codex:review`) antes del cambio.
5. **Cambio** con el visto bueno de Nelson: copia de `DATOS` y de `servidor.py` al disco externo, parar el `.py`, arrancar el binario en 8095 con los datos reales. Comprobar en el navegador (Chromium sin ventana, sin tocar la pantalla de Nelson) que la sesión sigue, que llegan los 23 agentes y que la historia no tiene huecos. 24 h de observación.
6. Retirar `servidor.py` del servicio (y más adelante del repo) solo cuando Nelson lo diga.

## Despliegue
- `deploy.yaml` hoy solo despliega la web. Se añade el paso del binario (copiar a `/opt/infra-panel/panel/bin/infra-panel`, reiniciar `infra-panel`) con su copia previa y verificación, y el test de `cargo test` a la lista de tests.
- Unidad systemd: misma `infra-panel.service`, usuario `panel`, `ExecStart` al binario. Se quita `PYTHONUNBUFFERED`. Se añade `MemoryMax=100M` (margen amplio; los `snmpbulkwalk` y `ping` cuentan en el cgroup).

## Requisitos previos
- Rust y el objetivo musl ya están en work (del agente). Solo se compila en work.
- `snmpbulkwalk` y `ping` siguen en CT 110 (ya están).

## Queda a criterio del que construye
- Organización en módulos, nombres internos y manejo de errores, siempre que un fallo en una parte no impida servir el resto, como hoy.
- Si `tiny_http` no permite pasar el SSE sin retenerlo, se puede escribir la respuesta del proxy directamente sobre el socket.
