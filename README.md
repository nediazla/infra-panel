# infra-panel

Panel propio de la infraestructura: topología, servicios, red y agentes.

## Control

- **Qué es:** Panel propio de la infraestructura: topología, servicios, red y agentes.
- **Dónde corre:** LXC panel, CT 110 en dl380 (desde 2026-11-11; antes proxmox1), 192.168.1.150:8095.
- **Cómo se trabaja:** Fuente aquí; los datos reales están en `/opt/infra-panel/datos` de la LXC. Alta de agentes con `alta.sh`.
- **Claves y datos:** `datos/` no se sube: contiene la clave de UniFi y datos reales.
- **Git:** Forgejo de casa, repositorio privado. A GitHub solo lo que Nelson diga.
- **Copias:** Forgejo a diario, en `/mnt/datos/copias-homelab/forgejo`.

## Copias (2026-11-08)

Los datos reales se copian diariamente desde la LXC a `/mnt/datos/copias-homelab/infra-panel/ultima.tar.gz`, con snapshot SQLite consistente y manifiesto SHA-256. Solo se conserva la última copia válida en el externo. CT 110 también está incluido en los vzdump de Proxmox1. Ventana 04:10, reintento cada media hora/al reanudar; motor en `~/agentes/forgejo/copias.py`. Ver `~/agentes/forgejo/COPIAS.md`.

**Agente (Rust, desde 2026-12):** `agente-rs/` → binario estático de ~1 MB (no necesita Python en los hosts; ~1 MB de RAM). Compilar: `cd agente-rs && cargo build --release --target x86_64-unknown-linux-musl`. `alta.sh <host>` lo instala: antes comprueba que funciona en el host (`infra-agente --una-vez` imprime el reporte sin enviarlo) y, si el agente nuevo no arranca, restaura la unidad anterior. El agente en Python (`infra-agente.py`) se retiró el 2026-12-05; está en el historial de git. El descubrimiento ARP (`DESCUBRIR`) no existe en la versión Rust.

Los agentes con `nvidia-smi` informan GPU, VRAM, temperatura y potencia; el panel muestra sus datos y conserva el histórico de la primera GPU.

## Mejoras del 2026-11-14 (ideas de `homelab-diagram`)
- **Abierto a Internet** (vista Red): `agente/expuesto.py` lee el VPS en solo lectura (ss + ufw + Caddyfile) y escribe `datos/expuesto.json`; marca «sin catalogar» cualquier dominio nuevo de Caddy. `agente/expuesto-actualizar.sh` + timer de usuario `expuesto-actualizar` (07:35) lo sube y avisa por la oficina. Catálogo de servicios y riesgos en el propio `expuesto.py`.
- **Velocidad real de los enlaces** (topología 3D): el backend guarda `enlace_vel` (Mbps, SNMP ifHighSpeed del puerto del switch) y la interfaz usa el grosor y la etiqueta (`Gi3/0/20 · 1G`). Enlaces extra de `topologia.json` aceptan `velocidad_mbps`.
- **Redes** (vista Red): `datos/redes.json` (ejemplo en `datos-ejemplo/redes.json`).
- **Exportar diagrama:** `exportar-diagrama/exportar.py --topologia … --redes … --salida out/ [--redactar] [--comprobar]` (ver su README).
- **Aviso:** `topologia.json` guarda la cadena SNMP en el campo `snmp` de los Cisco: no compartir ni subir ese fichero sin sanear (`datos-ejemplo/` ya va redactado).
- Pruebas: `cd panel && node test_web.cjs && node test_expuesto_web.cjs`; `cd agente && python3 -m unittest test_expuesto && ./test_instalar.sh`; `cd agente-rs && cargo test`; `cd panel-rs && cargo test && python3 ../panel/test_http.py rs target/release/infra-panel`; `cd exportar-diagrama && python3 -m unittest test_exportar`.
