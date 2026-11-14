# Exportador local de topología v2

Solo biblioteca estándar de Python. Sin red ni consultas a equipos.
`rsvg-convert` es opcional: genera PNG y recortes de cajas ampliados al 2×.
Las fuentes son genéricas (`monospace`).

Desde la raíz del worktree:

```bash
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json \
  --redes datos-ejemplo/redes.json --salida exportar-diagrama/out-v2/completa --comprobar
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json \
  --redes datos-ejemplo/redes.json --salida exportar-diagrama/out-v2/compacta --vista compacta --comprobar
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json \
  --redes datos-ejemplo/redes.json --salida exportar-diagrama/out-v2/sin-ips --sin-ips --redactar --comprobar
python3 -m unittest discover -s exportar-diagrama -v
```

`--vista completa` (predeterminada) sitúa la cadena de red arriba, los
hipervisores en tarjetas contenedor y sus invitados en cinco columnas.
Los puentes virtuales se convierten en secciones con nombre y red;
los grupos distinguen infraestructura y laboratorios mediante colores.
Los equipos restantes ocupan una banda inferior. La tabla de redes usa
fichas en tres columnas, con todos los campos originales y texto ajustado.
`--vista compacta` sustituye los invitados por recuentos LXC/VM de cada host;
conserva red, equipos sueltos, leyenda y tabla de redes.
El SO del host aparece cuando existe en los datos; no se inventa si falta.

Solo se dibujan enlaces entre equipos de red y de red a hipervisores.
Se conservan enlaces físicos paralelos y se completan relaciones `padre`
ausentes. Los túneles hacia invitados y enlaces virtuales internos se omiten.
Rutas ortogonales por canales superiores y margen lateral, sin cables por
invitado. Colores/grosores para 100M/1G/2.5G/10G; sin dato, gris fino con
etiqueta 1G (convención heredada, no medida real). Inalámbricos discontinuos.

`--sin-ips` sustituye IPv4/IPv6 completas y CIDR en todos los textos visibles,
incluidos nombres, SO y tabla de redes. Los sufijos abreviados como `.175`
no son direcciones completas y se conservan en nombres y descripciones.
`--redactar` sustituye dominios nd2tech.com, MAC e IP públicas; conserva
IP privadas. Ambas opciones se pueden combinar. El exportador selecciona
campos mediante lista blanca antes de sanear: nunca consulta el valor del
campo de credencial `snmp`, ni lo exporta como texto o metadato. Los campos
SSH/web tampoco se muestran. Los ejemplos completos conservan las IP del
fixture; para publicar usa la variante `sin-ips`.

`--comprobar` verifica contención declarada, solapes entre cajas sin relación
de ascendencia (incluidas etiquetas y fichas de redes) y límites de texto
con una estimación conservadora. Una caja contenida sin parentesco explícito
sigue siendo un error. Rechaza ciclos, padres desconocidos, IDs repetidos y
extremos desconocidos, incluso si el enlace se omitiría en esta vista.
Los tests también comprueban que los cables del ejemplo no atraviesan nodos.
No es un motor tipográfico ni un optimizador general de grafos: topologías
más grandes requieren revisión visual y pueden superar las dimensiones del
ejemplo. Los cruces entre cables en los canales no implican conexión.

Cada salida contiene `diagrama.svg`, `diagrama.png` y `recortes/NNN.png`
(si existe el conversor). Usar carpetas diferentes para cada variante.
El objetivo de ≤2400×3000 se verifica con los datos de ejemplo, en ambas vistas.

**Nota (Claude, 2026-11-14):** `--sin-ips` oculta las IPs completas **y** los últimos octetos sueltos que asoman en nombres y textos (`ESP32 .156`, `Proxmox (.235)`, `(.100-.199)`); no toca versiones como `16.12.14` o `9.2`. Combínalo con `--redactar` para publicar. Cables (v3, 2026-11-14): la cadena de red se dibuja como un organigrama: segmento recto entre vecinos con su velocidad pegada, arcos anidados por encima de la fila para los saltos (los cortos por dentro) y un único tronco por el margen izquierdo hacia los servidores; varios cables al mismo servidor se funden en una etiqueta («2×1G»). Un servidor sin máquinas en la topología lo dice. Medido con los datos de ejemplo: 3 cruces entre cables, frente a 22 de la v2 anterior (hay una prueba que falla si pasan de 5).
