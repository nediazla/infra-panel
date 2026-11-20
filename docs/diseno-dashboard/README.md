# Dashboard — 14 de noviembre de 2026

Petición directa de Nelson: mejorar aspecto y utilidad de la portada.

Nueva jerarquía: estado general, indicadores, alertas/servicios/recursos/capacidad e histórico. Mayor contraste, menos efectos decorativos, navegación móvil con etiquetas y foco de teclado visible. Los servicios sin estado confirmado ya no se cuentan como servicios que no responden en los indicadores.

Cambios: `panel/web/index.html`, `panel/web/app.js`, nueva `panel/web/dashboard.css`. El backend y la recogida de datos no cambian.

Validación: 52 unittest de servidor; test_web.cjs; test_expuesto_web.cjs; node --check; git diff --check. Chromium headless a 1440×1080 y 390×844: sin desbordamiento, cuatro paneles operativos, contador con servicio sin HTTP y aviso crítico comprobados. Capturas con datos sintéticos, sin datos ni credenciales reales. No se ha validado la conexión con producción.

Estado: PUBLICADO en LXC panel el 2026-11-14, con permiso explícito de Nelson. Copia previa de web verificada: `/root/infra-dashboard-antes-20261114-175632.tgz` (SHA-256 `0252d278c7c5798d17d6a0d73f03e7de4bc191835943f693e37c073e81be3f2a`). Actualizados únicamente index.html, app.js y dashboard.css mediante sustitución de ficheros preparados; datos y backend intactos, sin reinicio. Comprobado HTTP 200 y SHA-256 idéntico al local en los tres recursos por http://192.168.1.150:8095; servicio infra-panel activo. No se ha probado sesión autenticada en producción; diseño validado previamente con datos sintéticos. Cambios locales todavía sin commit.

## Router junto al switch

Publicado el 2026-11-14 por petición de Nelson: Cisco 2901 a izquierda de Cisco 3650 en última fila; apilados en móvil. Datos SNMP existentes: interfaces físicas activas, CPU, RAM y uptime, con estado vacío/error escapado. Pruebas añadidas a test_web.cjs para ceros/nulos, selección del router Cisco, exclusión de subinterfaces y escape. Chromium1440/390 valida posiciones y ausencia de desbordamiento. HTTP200 y checksums correctos, servicio activo. Copia previa `/root/infra-router-antes-20261114-180057.tgz`.

## Métricas reales del router

Corregido y publicado 2026-11-14: fallback a CISCO-MEMORY-POOL-MIB cuando no responde RAM de CISCO-PROCESS-MIB, solo índices usados/libres comunes. Temperatura máxima añadida a la tarjeta. Verificación real tras cambio: CPU0% (router devuelve0 para medias1/5min), RAM25,749%, temperatura máxima52°C. 55 unittest y JS correctos; servicio reiniciado/activo y JS servido idéntico al local. Copia `/root/infra-router-metricas-antes-20261114-180327.tgz`.

## GPU en portada y Equipos

Publicado 2026-11-14: dos tarjetas GPU para work/iMac con uso, VRAM GiB, temperatura y consumo. En Equipos: gráfica de GPU y VRAM de primera GPU (misma que conserva backend), métricas actuales y aviso de lectura antigua tras95s. Carga panorama también al entrar directamente en Equipos; refresco cada minuto. Pruebas JS y Chromium1440/390 correctas; HTTP200/hash idénticos y servicio activo sin reinicio. Agentes existentes ya enviaban NVIDIA y AMD; iMac no accesible actualmente, se indica su último reporte como antiguo. Copia `/root/infra-gpu-dashboard-antes-20261114-181505.tgz`.

## Aspecto cristal y vistas en árbol — 2026-11-15

Petición de Nelson (vídeo de referencia + imagen de fondo de sala de servidores). Publicado en LXC panel el mismo día; copias previas `/root/infra-cristal-antes-20261115-183148.tgz` y `/root/infra-arbol-antes-20261115-184147.tgz`.

- `estilo-cristal.css` (último en cargarse; la foto va incrustada en base64 porque el servidor no sirve .webp): fondo fijo, tarjetas de vidrio esmerilado. Para volver atrás, quitar su `<link>`.
- `vistas.css` + `vistas.js` (se cargan después de `app.js` y redefinen `pintarTarjetas`, `pintarAlertas`, `pintarAccesos`, `pintarRed`; `app.js` conserva las originales).
- Inicio: 6 cifras en 2 filas de 3 (sin «Consumo DL380»); el resto tras el botón «Ver más detalle».
- Equipos: árbol equipo físico → LXC/VM → servicios y contenedores Docker (servicios por `host` de `servicios.json`, hospedador por la cadena `padre`, saltando vswitch/ESXi). Estado desplegado en localStorage `eq.abiertos`.
- Red, Accesos y Alertas en tarjetas. El menú ya no tiene «Servicios» (`#servicios` redirige a Equipos).
- Topología sin cambios.
