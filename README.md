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

Los agentes con `nvidia-smi` informan GPU, VRAM, temperatura y potencia; el panel muestra sus datos y conserva el histórico de la primera GPU.
