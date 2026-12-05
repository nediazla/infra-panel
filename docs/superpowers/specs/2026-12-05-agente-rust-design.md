# Agente del panel en Rust — diseño corto (2026-12-05)

## Por qué
Nelson quiere resultados: el mismo agente, más ligero y sin depender de Python en cada host.
Hoy `agente/infra-agente.py` gasta entre 9 y 67 MB de RAM por host (23 agentes, todos x86_64).
Después servirá de ejemplo real para una clase de Rust en nd2tech.

## Objetivos
- Un binario estático (`x86_64-unknown-linux-musl`) que envíe **el mismo JSON** a `/api/reporte` cada 30 s.
- Misma config (`/etc/infra-agente.conf`: PANEL, TOKEN, NOMBRE) y mismo servicio systemd `infra-agente`.
- RAM objetivo: menos de 10 MB en un host Proxmox y menos de 5 MB en un LXC.
- Volver atrás en un paso: el `.py` sigue en el repo y `instalar.sh` puede instalar cualquiera de los dos.

## No objetivos
- No se cambia el panel ni el formato del JSON (no se añaden ni se renombran campos).
- No se porta el descubrimiento ARP (`DESCUBRIR`): está dormido. Si aparece en la config, se registra un aviso y se envía `vecinos: null`, igual que hoy.
- Sin TLS: el panel es http en la LAN.

## Anti-objetivos (sería un fracaso aunque funcione)
- Que el panel pierda datos de algún host (GPU, Docker, VMs de Proxmox, actualizaciones) tras migrarlo.
- Migrar los 23 hosts de golpe.

## Opciones consideradas
1. **Traducción fiel, binario estático — ELEGIDA.** El panel no se toca; migración host a host con vuelta atrás inmediata.
2. Traducción con mejoras: descartada, mezcla dos cambios y obliga a tocar el panel.
3. Agente existente (node_exporter, Vector): descartada, el panel es propio y habría que rehacer la recogida.

## Cómo (decisiones de Claude, corregibles)
- Código en `infra-panel/agente-rs/` (crate `infra-agente`), versión del agente `"2.0-rs"`.
- Dependencias mínimas: `serde`/`serde_json` (JSON), `ureq` sin TLS (POST), `libc` (statvfs, loadavg, hostname). Sin tokio: dos hilos de `std` (bucle principal + actualizaciones cada 30 min), igual que el `.py`.
- Lo mismo que hace el `.py`: `/proc` y `/sys` se leen directamente; `systemctl`, `pvesh`/`qm`/`pct`, `apt-get -s`/`checkupdates`, `nvidia-smi`, `lspci`, `ip` y `systemd-detect-virt` se llaman como comandos; Docker por el socket unix con HTTP/1.0 a mano.
- Perfil release: `lto`, `strip`, `panic = "abort"`, `opt-level = "s"`.
- Opción `--una-vez`: imprime el reporte en stdout sin enviarlo (para comparar).
- `instalar.sh`: si junto a él está el binario `infra-agente`, instala ese; si no, el `.py`. `alta.sh` copia el binario si existe (o el `.py` con `AGENTE=py`).

## Verificación
1. Pruebas unitarias con ficheros de ejemplo de `/proc`, `/sys` y las salidas de los comandos (redactadas por Codex).
2. Comparar el JSON de `--una-vez` con el del `.py` (mismas claves y tipos; los valores pueden variar) en work (GPU y Docker), un host Proxmox y un LXC.
3. Piloto en `vpn` (LXC sencillo): 24 h viendo el host en el panel, sin huecos en la historia y con la RAM medida.
4. Revisión de Codex (`/codex:review`) antes de extenderlo.
5. Resto de hosts por tandas (LXC → Proxmox → work, VPS e iMac), cada tanda con el visto bueno de Nelson.

## Requisitos previos
- Rust no está instalado en work: `sudo pacman -S rustup` (lo ejecuta Nelson), después `rustup default stable` y `rustup target add x86_64-unknown-linux-musl`. Ocupa ~1,5 GB y `target/` unos cientos de MB. Solo se compila en work.

## Queda a criterio del que construye
- La organización interna en módulos, los nombres internos y el manejo de errores, siempre que un fallo de una parte (GPU, Docker, pvesh) no impida enviar el resto, como hoy.
