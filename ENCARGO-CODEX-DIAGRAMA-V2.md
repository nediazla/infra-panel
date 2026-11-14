# Encargo para Codex: diagrama exportable v2 (maquetación)

Contexto: `exportar-diagrama/exportar.py` (hecho por Codex el 2026-11-14, ver su README) genera un SVG/PNG de la topología pero la maquetación es una
sola columna enorme (2480×6734 px con 46 nodos) con cables largos cruzados: correcto pero ilegible para documentación, clases o un reel.
Nelson quiere una **v2 de la maquetación** inspirada en los diagramas de r/homelab: servidores que contienen sus máquinas, equipos de red arriba.

## Reglas (no negociables)
- Trabajas SOLO en este worktree (`~/infra-panel-codex2`, rama `codex/diagrama-v2`) y SOLO en `exportar-diagrama/` (+ su README/tests).
  NO toques `panel/` ni nada fuera de `exportar-diagrama/` y este encargo: otra sesión de Codex está editando `panel/` en otro directorio.
- Sin despliegues, sin SSH a ningún equipo, sin red. Datos de ejemplo: `datos-ejemplo/topologia.json` y `datos-ejemplo/redes.json` (ya redactados).
- NUNCA leas, imprimas ni uses el campo `snmp` de ningún nodo (es una credencial; aquí vale «REDACTADA» pero el código no debe volcarlo jamás).
- Solo biblioteca estándar de Python; PNG opcional con `rsvg-convert` si existe. No dependas de fuentes concretas (`sans-serif`/`monospace`).
- Commits: no puedes escribir en el índice de git de este worktree; deja los cambios sin commit y lo hará Claude. Escribe un `RELEVO-DIAGRAMA-V2-CODEX.md` al final.

## Qué debe hacer la v2
1. **Cadena de red arriba**, en una fila (o dos): Internet → router ISP → switches/routers → AP/extensores, usando `padre` y `tipo` (`internet`, `router`, `switch`, `wifi`, `extensor`…).
2. **Servidores como tarjetas contenedor**: cada `hipervisor` (dl380, proxmox2…) es una tarjeta grande con su nombre, IP y SO, y DENTRO sus invitados (`vm`, `lxc`, nodos cuyo `padre` es el hipervisor o un `vswitch` hijo) en una **cuadrícula compacta** (3-5 columnas), cada invitado una cajita con nombre, tipo y (si no se oculta) IP. Los `vswitch` (vmbr1/2/3…) se muestran como sub-grupos dentro de la tarjeta con su red (`red`) en la cabecera.
3. **Grupos con identidad**: `grupo` ("Lab LPI", "Lab Windows", "Infraestructura"…) = franja o sub-tarjeta con color propio. Equipos sueltos (PC, IoT, móviles) en una banda inferior en cuadrícula.
4. **Cables**: solo los de la cadena de red y los de servidor→switch (no un cable por invitado: el invitado va dentro de su servidor). Grosor y color según `velocidad_mbps` como ya hace v1 (100M/1G/2.5G/10G) con etiqueta pequeña; punteado para inalámbrico. Enrutado ortogonal, sin cruzar tarjetas.
5. **Tamaño**: para los datos de ejemplo el PNG debe quedar **≤ 2400 px de ancho y ≤ 3000 px de alto** (idealmente ~16:10 o 4:5), legible a tamaño real.
6. **Opciones** (mantén las de v1: `--redactar`, `--comprobar`, `--redes`, `--salida`): añade `--sin-ips` (oculta TODAS las IPs, también las privadas, para publicar en redes) y `--vista {completa,compacta}` (compacta = solo hipervisores con recuentos «14 contenedores · 2 VM», sin listar invitados).
7. **Tabla de redes** y **leyenda** de velocidad como en v1, pero compactas (columna lateral o franja inferior).
8. La **comprobación de solapes** de v1 debe seguir funcionando y cubrir las nuevas cajas anidadas (invitado dentro de su tarjeta ES válido; solape entre hermanos NO).

## Criterio de hecho
- Tests existentes de v1 siguen pasando (ajusta los que dependan del layout antiguo y explícalo) + tests nuevos: caben en el tamaño máximo, invitados dentro de su tarjeta, 0 solapes entre hermanos, `--sin-ips` no deja ninguna IP en el SVG, `--redactar` no deja `nd2tech.com` ni MACs, nunca aparece el campo `snmp`.
- Genera con datos de ejemplo `out-v2/diagrama.svg|png` en modo completo, compacto y con `--sin-ips`, y **MIRA el PNG y sus recortes** (tú mismo) buscando texto cortado, cajas solapadas y cables cruzando tarjetas. Describe en el relevo lo que ves y lo que no pudiste comprobar.
- README actualizado con las nuevas opciones. Informe corto al final.
