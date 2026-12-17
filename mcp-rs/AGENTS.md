# AGENTS.md — mcp-rs (MCP de solo lectura)

- Servidor MCP por stdio (`infra-mcp`, instalado en `~/.local/bin`) para Claude Code y Codex. Inicia sesión en el panel
  con la clave de `~/.config/infra-panel-cred.txt` y SOLO hace GET a las rutas de la tabla `RUTAS`.
- Regla: aquí no entra ninguna herramienta que cambie nada. Las acciones irían en un servicio APARTE,
  con lista blanca, autenticación propia y registro de cada uso (modelo rocketmq-mcp-control), y solo cuando
  Nelson decida qué acciones permitir. Ver `~/conocimiento/rocketmq-rust/INDICE.md`.
- Las respuestas son para un modelo: mantenlas pequeñas (`infra_resumen` ≈ 10 KB frente a 240 KB de `infra_estado`).
- Hecho = `cargo test -q --release` en verde. Después: `install -m755 target/release/infra-mcp ~/.local/bin/`.
