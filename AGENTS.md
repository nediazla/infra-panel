# AGENTS.md — infra-panel

Reglas para agentes (Codex, Claude). Lee también el AGENTS.md de cada carpeta que toques, de la raíz hacia abajo:
la carpeta más concreta manda en lo suyo y hereda el resto.

## Mapa

| Ruta | Qué es | Guía local |
|---|---|---|
| `panel-rs/` | Servidor del panel en Rust (producción en la LXC panel .150:8095) | [panel-rs/AGENTS.md](panel-rs/AGENTS.md) |
| `panel/web/` | Web estática del panel (JS sin build) | esta guía |
| `agente-rs/` | Agente push de cada host (binario musl) | [agente-rs/AGENTS.md](agente-rs/AGENTS.md) |
| `mcp-rs/` | MCP de solo lectura para Claude/Codex (stdio) | [mcp-rs/AGENTS.md](mcp-rs/AGENTS.md) |
| `datos-ejemplo/` | Datos de prueba. `datos/` en work está desactualizado: los reales están en `/opt/infra-panel/datos` de la LXC | — |

## Forma de trabajar
- Antes de editar: `git status --short`. No pises cambios sin commit de otro agente (mira `~/COORDINACION.md`).
- Sin refactors, formateos ni subidas de versión de dependencias que no se hayan pedido.
- Los scripts de un solo uso, sus datos y sus logs van fuera del repo (`/tmp` o scratchpad).
- Ramas, commits, push y despliegues solo si se piden. Producción (LXC panel) solo con permiso de Nelson:
  despliega Claude con la skill `safe-deploy` (`deploy.yaml`).
- Nada de Python en el servidor: se retiró el 2026-12-08. Los cambios del backend van en `panel-rs`.
- Web: rutas de API RELATIVAS (`api/estado`, nunca `/api/...`): el panel también se sirve bajo `/panel/`.
- Claves y tokens nunca en el repo (`datos/` y `*.key` están en .gitignore).

## Comprobar (lo mismo que ejecuta el despliegue)
```
cd panel && node test_web.cjs && node test_expuesto_web.cjs
cd panel-rs && cargo test -q --release
cd panel-rs && cargo build -q --release && cd .. && python3 panel/test_http.py rs panel-rs/target/release/infra-panel
```
Codex no puede lanzar Chromium (su sandbox aborta): las capturas las hace Claude.
