# Relevo diagrama v2 — Codex

2026-11-14. Trabajo local terminado en `~/infra-panel-codex2`, rama
`codex/diagrama-v2`. Cambios SIN COMMIT; índice intacto. No se ha usado red,
SSH ni despliegue. Solo se ha escrito dentro de `exportar-diagrama/`.

## Resultado

- Red física arriba en una fila, ordenada por ascendencia y tipo.
- Hipervisores como contenedores con nombre, IP y SO disponible. Invitados
  en cinco columnas; secciones por puente virtual y grupo, con red en cabecera.
- Infraestructura azul, Lab LPI verde y Lab Windows amarillo; equipos sueltos
  en banda inferior. Leyenda y todas las redes en fichas compactas inferiores.
- Solo cables de red y red→hipervisor, ortogonales y por fuera de tarjetas.
  Enlaces físicos paralelos conservados; invitados y túneles internos sin cables.
- Nuevas opciones `--sin-ips` y `--vista completa|compacta`; opciones v1 mantenidas.
  La compacta muestra 14 contenedores y 9 VM en dl380, 0/0 en proxmox2 según
  los datos de ejemplo. No inventa SO de proxmox2, ausente en el fixture.
- Lista blanca de campos: no se consulta el valor de `snmp` ni se serializa.
  La prueba centinela falla si se intenta consultar esa clave.
- Comprobador con parentesco explícito: contención válida de descendientes,
  rechazo de solapes entre hermanos, cajas fuera del padre y texto fuera de caja.
  Incluye las etiquetas de cables y fichas de redes.

## Artefactos

Dentro de `exportar-diagrama/out-v2/`:

| Variante | Tamaño SVG/PNG | Contenido |
|---|---|---|
| `completa/` | 2200×2311 px | Invitados e IP del ejemplo |
| `compacta/` | 2200×1511 px | Recuentos de invitados |
| `sin-ips/` | 2200×2311 px | Completa con `--sin-ips --redactar` |

Cada carpeta contiene `diagrama.svg`, `diagrama.png` y `recortes/` al 2×.
La primera y segunda variante conservan las direcciones del fixture por diseño;
la tercera no contiene ninguna IPv4/IPv6 completa ni CIDR. Los sufijos `.175`
y similares en nombres/descripciones se conservan: no son direcciones completas.

## Validación

`python3 -m unittest discover -s exportar-diagrama -v`: **11 pruebas OK**.
Las seis pruebas v1 se conservan; la fixture de velocidades ahora declara
`tipo: switch`, porque los equipos genéricos ya no reciben cables en v2.
No se debilitó la comprobación de colores, grosores ni discontinuos.

Nuevas pruebas: dimensiones máximas en ambas vistas; contención y ausencia de
solapes en el ejemplo; rechazo de solapes entre hermanos y contención no
declarada; anonimización IPv4/IPv6 en texto libre; centinela de credenciales;
segmentos ortogonales sin atravesar tarjetas del ejemplo. Las pruebas v1
verifican también XML, redacción de dominio/MAC, IDs duplicados y ciclos.
Las tres invocaciones CLI con `--comprobar` dieron 46 nodos y 0 errores.
`git diff --check`: correcto.

## Revisión visual realizada

He abierto los PNG generales de las tres variantes y recortes ampliados:
Infraestructura (`completa/recortes/009.png`), invitado anonimizado
(`sin-ips/recortes/027.png`), sección vmbr2
(`sin-ips/recortes/030.png`) y tarjeta de recuentos de dl380
(`compacta/recortes/008.png`), además de una etiqueta de cable.

Nombres, tipos, IP y cabeceras visibles, sin texto cortado; invitados dentro
de sus grupos y del servidor, sin solapes. Tabla de redes con ajuste de línea,
sin cortar descripciones. Los cables pasan por encima de la red o por el
margen izquierdo y los espacios entre hosts; no atraviesan tarjetas. Separé
los puntos de entrada al host para que las etiquetas de sus enlaces no se
amontonen. La última regeneración fija también el fondo de los recortes.

Persisten cruces entre cables y tramos compartidos en los canales externos;
no indican conexión. No es un optimizador de grafos ni promete ausencia de
cruces cable/cable. No he revisado individualmente todos los recortes, fuentes
de sustitución de otros sistemas, impresión ni un reel en teléfono. El máximo
de tamaño y las rutas están validados para este ejemplo; topologías mayores
necesitan su revisión visual. `--comprobar` estima anchuras, no mide glifos.

## Archivos y coordinación

Modificados: `exportar.py`, `test_exportar.py`, `README.md`.
Nuevos: este relevo y los artefactos `out-v2/` (pueden estar ignorados por git).
El encargo ya figuraba añadido al índice al empezar; no lo he tocado.

Leído `/home/xnoxos/COORDINACION.md` al inicio. No actualizado: está fuera de
las raíces de escritura permitidas y el encargo prohíbe modificar fuera de
`exportar-diagrama/`. Claude puede registrar en «Hecho»: diagrama v2 terminado,
11 pruebas OK, artefactos revisados, SIN COMMIT y SIN DESPLEGAR.
