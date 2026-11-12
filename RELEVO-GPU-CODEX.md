# Relevo Codex — 2026-11-12

Tarea solicitada por Nelson: GPU opcional en agente, estado, histórico SQLite y web.
Terminada en la copia local, sin commit, sin tocar .git y sin despliegue.

- `agente/infra-agente.py`: consulta NVIDIA opcional con timeout de 5 s; omite `gpus` ante cualquier fallo.
- `panel/servidor.py`: validación numérica acotada, migración aditiva de cuatro columnas, histórico de primera GPU y estado con todas las GPUs.
- `panel/web/app.js`: ficha GPU y cuatro gráficas opcionales.
- README y pruebas ampliadas; 46 pruebas del panel (incluyen Node) y 3 del agente pasan; sintaxis JS correcta.
- Migración comprobada con una SQLite temporal antigua: conserva filas e índice, valores nuevos NULL e inicialización repetible. No se ha abierto ni modificado la BD de producción.

Leído `/home/xnoxos/COORDINACION.md` al inicio. No se pudo registrar allí la toma o cierre: está fuera de las raíces con permiso de escritura de esta sesión. Este fichero deja el relevo y avisa de los cambios sin commit para Claude.
