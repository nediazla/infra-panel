# Relevo para Claude — redes y diagrama

2026-11-14 · Worktree `/home/xnoxos/infra-panel-codex` · rama `codex/redes-y-diagrama`.
Tareas A y B implementadas y probadas localmente. Sin SSH, despliegues, push,
consultas a equipos ni lectura de datos operativos. Solo ejemplos y fixtures.

## A: tabla de redes

- `panel/servidor.py`: `REDES = Json("redes.json", [])`, recarga automática y
  campo `redes` en `/api/estado`; conserva el contrato previo.
- `panel/web/redes.js` y `redes.css`: tabla con siete columnas, valores escapados,
  VLAN 0 conservada, nulos como raya y estado vacío; scroll horizontal contenido.
  Reutiliza variables del tema y clases existentes.
- `index.html`: contenedor propio y carga del módulo antes de app.js.
- **Única línea añadida a app.js**: `window.pintarRedes(ESTADO.redes);` tras recibir
  el estado en `refrescar`. Al fusionar con `claude/mejoras-panel`, conservarla.
  La tabla se actualiza aunque `/api/red` (UniFi) falle.
- `datos-ejemplo/redes.json` ya existía; permanece intacto. En producción habrá
  que aportar ese archivo al directorio de datos cuando Nelson autorice publicar.

## B: exportador

`exportar-diagrama/exportar.py`, README y pruebas. SVG autocontenido, PNG opcional
con rsvg-convert y recortes 2×. Árbol por profundidad de padre en columnas,
bandas por grupo, enlaces explícitos más los padres que falten; nombres, tipos,
IPs y SO ajustados en líneas. Leyenda y tabla de redes bajo la topología.

Velocidades 100/1000/2500/10000 usan grosores 1.5/2.5/4/6 y colores distintos;
sin dato 1G gris de grosor 1. No se inventan velocidades para los ejemplos.
Redacción recursiva antes del layout; comprueba dominio propio, MAC e IP pública.
Detector de cajas y límites de texto incluye etiquetas y tabla; CLI devuelve
código distinto de cero y lista de problemas con `--comprobar`.

Generados y revisados: **46 nodos, tres bandas, seis redes, cero solapes y cero
textos fuera de caja detectados**, en ambas variantes:

- `/tmp/redes-diagrama-normal/diagrama.svg` y `diagrama.png`, `recortes/*.png`.
- `/tmp/redes-diagrama-redactado/diagrama.svg` y `diagrama.png`, `recortes/*.png`.
- Vista general inicial y recortes finales inspeccionados: cajas legibles,
  texto ajustado, IP pública oculta, etiquetas 1G separadas junto al destino.

## Validación reproducible

Desde la raíz del worktree:

```bash
python3 -m unittest discover -s panel -q
python3 -m unittest discover -s agente -q
python3 -m unittest discover -s exportar-diagrama -q
node panel/test_web.cjs
node --check panel/web/app.js
node --check panel/web/redes.js
python3 -m py_compile exportar-diagrama/exportar.py panel/servidor.py
git diff --check
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json --redes datos-ejemplo/redes.json --salida /tmp/redes-diagrama-normal --comprobar
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json --redes datos-ejemplo/redes.json --salida /tmp/redes-diagrama-redactado --redactar --comprobar
```

Resultado: 49 pruebas del panel + 4 del agente + 6 del exportador = **59 Python**,
JavaScript y sintaxis correctos. Ambos exportados con PNG/recortes, rsvg disponible.

## Límites y riesgos pendientes

- Navegador real no validado: Chromium headless no arranca en este sandbox
  (`setsockopt: Operation not permitted`). Pendiente revisar tabla móvil/escritorio
  y apariencia clara/oscura; módulo probado con DOM mínimo y ejemplos.
- La estimación tipográfica es conservadora, no medición de glifos reales. El
  detector comprueba cajas y texto, no cruces entre cables. El SVG es grande y
  requiere zoom. Redacción de texto libre no equivale a garantía universal de
  anonimización; revisar antes de compartir.
- No se han tocado datos fuera de ejemplos ni archivos de Claude.
- Incidencia de manejo: la lectura inicial completa del JSON de ejemplo volcó
  un campo SNMP en la salida de herramienta. Debió filtrarse. Su valor no se
  reproduce en este informe ni se incorpora al diagrama; las inspecciones
  posteriores se limitaron a claves y datos necesarios.

## Commits y coordinación: bloqueados por permisos

**No hay commits nuevos.** El intento de `git add panel` falló antes de poder
crear el índice:

`fatal: Unable to create '/home/xnoxos/infra-panel/.git/worktrees/infra-panel-codex/index.lock': Read-only file system`

El código está en el worktree autorizado, pero el índice y las referencias Git
residen fuera. No se ha sorteado la restricción ni modificado otra rama. Quedan
los cambios sin commit, que se deben conservar. Separación propuesta al poder
escribir los metadatos Git:

1. `panel/`: «Añade tabla de redes recargable en la vista Red».
2. `exportar-diagrama/`: «Añade exportador SVG y PNG con redacción y comprobación».
3. Este relevo: «Documenta validación y relevo de redes y diagrama».

`/home/xnoxos/COORDINACION.md` se leyó al iniciar. La tarea ya constaba en curso.
No se puede actualizar al terminar porque también queda fuera de las rutas de
escritura permitidas (solo este worktree y /tmp). Claude debe mover su fila a
«Hecho» con fecha 2026-11-14, indicando implementación local, 59 pruebas y cambios
sin commit por este bloqueo. No interpretar esta limitación como tarea desplegada.
