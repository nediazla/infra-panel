# Encargo para Codex: tabla de redes + diagrama exportable (infra-panel)

Pedido por Nelson el 2026-11-14 tras ver `Goblinmine/homelab-diagram` (NO lo instalamos; solo copiamos ideas).
Claude trabaja en paralelo en otra rama (`claude/mejoras-panel`, directorio ~/infra-panel) en: tarjeta "Expuesto a Internet",
y velocidad real de enlaces (grosor del cable). **Tú trabajas SOLO en este worktree** (`~/infra-panel-codex`, rama `codex/redes-y-diagrama`).

## Reglas (no negociables)
- NO despliegues nada, NO entres por SSH a ningún equipo (LXC panel, Proxmox, VPS, Cisco), NO toques producción. Todo es local y con datos de ejemplo.
- NO imprimas ni guardes contraseñas/tokens. No uses datos fuera de `datos-ejemplo/`.
- No toques `app.js` salvo una línea mínima si es imprescindible: el código nuevo de interfaz va en un fichero nuevo `panel/web/redes.js` cargado desde `index.html` con un `<script>` (así no chocamos con los cambios de Claude en `app.js`).
- Commits pequeños en la rama `codex/redes-y-diagrama`, mensaje en español. No hagas push.
- Sin dependencias nuevas de pago ni de red. Python solo biblioteca estándar (opcional `rsvg-convert` para PNG si existe; si no existe, solo SVG y lo dices).

## Tarea A: tabla de redes en la vista Red
- Dato: `redes.json` (lista) en el directorio de datos del panel, leído por `panel/servidor.py` igual que `topologia.json` (clase `Json`, se recarga solo). Valor por defecto `[]`. Ejemplo en `datos-ejemplo/redes.json`.
- Contrato de cada red: `id, nombre, cidr, vlan (int|null), puerta, dhcp, uso, acceso`.
- API: expón las redes en el estado que ya usa el frontend (mira cómo `TOPO` llega a `ESTADO`), sin romper lo existente.
- Interfaz: en la vista **Red** (función `pintarRed` en app.js; engánchate sin reescribirla, p. ej. con un evento/`window.pintarRedes` que `redes.js` define y que app.js llama con una sola línea si hace falta) añade una tarjeta "Redes" con tabla: Red · CIDR · VLAN · Puerta · DHCP · Uso · Acceso desde casa. Estilo coherente con las tarjetas actuales (reutiliza clases CSS existentes; mira `estilo.css`). Responsive y sin romper el tema oscuro/claro.
- Pruebas: amplía `panel/test_servidor.py` (API devuelve redes, vacío por defecto) y `panel/test_web.cjs` si procede. Deben pasar los tests existentes.

## Tarea B: exportador de diagrama estático (SVG/PNG) desde `topologia.json`
- Fichero nuevo `exportar-diagrama/exportar.py`, autocontenido. Uso: `python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json [--redes datos-ejemplo/redes.json] --salida out/ [--redactar]`.
- Entrada: `topologia.json` con `nodos` (id, nombre, tipo, ip, padre, modelo, so, ssh, web, grupo, red…) y `enlaces` (a, b, etiqueta, tipo, clase, punteado y, **opcional**, `velocidad_mbps` int). Mira `datos-ejemplo/topologia.json` real.
- Salida: `out/diagrama.svg` (y `out/diagrama.png` con `rsvg-convert` si está). Disposición en árbol por `padre` (internet/ISP → router → switches → hipervisores → VMs/LXC), cajas con nombre, tipo, IP y SO; agrupa por `grupo` (p. ej. "Lab LPI", "Lab Windows"). Debajo: leyenda y la tabla de redes si se pasa `--redes`.
- **Grosor del cable = velocidad real:** usa `velocidad_mbps` (100, 1000, 2500, 10000 → grosores crecientes y color) con una etiqueta pequeña "1G"/"10G" junto al cable; sin dato, 1G por defecto y línea fina gris. Enlaces `punteado` o inalámbricos punteados.
- **`--redactar`:** sustituye dominios propios (`nd2tech.com` y subdominios → `example.com`), IPs públicas, MACs, número de serie, SSIDs y cualquier campo `ssh`/`web` con credenciales; las IPs privadas se conservan. Comprueba con una prueba que el SVG redactado NO contiene `nd2tech.com` ni MACs.
- **Comprobación de solapes (idea del vídeo):** función que calcula las cajas del SVG y falla si dos se solapan o si hay texto fuera de su caja; `exportar.py --comprobar` la ejecuta y devuelve código ≠ 0 con la lista. Después de exportar, además genera recortes ampliados `out/recortes/*.png` (si hay rsvg-convert) para revisarlos a ojo.
- Pruebas: `exportar-diagrama/test_exportar.py` (unittest, solo estándar): genera con los datos de ejemplo, verifica SVG válido (xml.etree), sin solapes, redactado correcto y grosor por velocidad.
- Fuentes: familia genérica `sans-serif`/`monospace` (no dependas de Fira).

## Criterio de hecho
1. Todos los tests (los existentes + los nuevos) pasan; di el comando exacto.
2. `exportar.py` produce un SVG legible con los datos de ejemplo, con y sin `--redactar`; menciona qué ves (nº de nodos, que no hay solapes).
3. Informe corto al final: qué hiciste, qué NO pudiste comprobar (p. ej. el aspecto real en el navegador), riesgos, y los commits. Escribe además `RELEVO-REDES-DIAGRAMA-CODEX.md` con lo que Claude debe saber al fusionar.
