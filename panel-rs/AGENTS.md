# AGENTS.md — panel-rs (servidor)

- Es una traducción fiel del antiguo servidor.py: mismas rutas, JSON, datos y cookies. No cambies el formato
  de una respuesta sin revisar quién la consume (`panel/web/app.js`, Mirador, oficina, `mcp-rs`).
- Rutas de solo lectura con sesión: `/api/estado`, `/api/red`, `/api/panorama`, `/api/historia`,
  `/api/servicios_historia`. Las de escritura usan el token de cada agente (`/api/reporte`, `/api/wazuh`).
- ureq: `max_idle_connections(0)` con la iLO 4 (cierra las conexiones reutilizadas).
- Sin `MemoryMax` en la unidad: con 100M la caché del histórico bloqueaba SQLite.
- Hecho = `cargo test -q --release` y `panel/test_http.py rs` en verde.
