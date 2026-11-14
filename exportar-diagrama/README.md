# Exportador local de topología

Solo Python estándar. `rsvg-convert` es opcional: si existe, se generan también
PNG y recortes ampliados (2×) de cajas y celdas. No se consulta ningún equipo.

```bash
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json \
  --redes datos-ejemplo/redes.json --salida /tmp/diagrama --comprobar
python3 exportar-diagrama/exportar.py --topologia datos-ejemplo/topologia.json \
  --redes datos-ejemplo/redes.json --salida /tmp/diagrama-redactado --redactar --comprobar
python3 -m unittest discover -s exportar-diagrama -v
```

El SVG dispone columnas según la profundidad de `padre` y bandas por `grupo`.
Conserva enlaces explícitos y completa las relaciones padre/hijo ausentes.
Rechaza ciclos, padres inexistentes, IDs repetidos y extremos desconocidos.
Los colores y grosores representan `velocidad_mbps`; sin dato usa gris fino,
etiqueta 1G y una aclaración en la leyenda. No deduce velocidades reales.
Los enlaces inalámbricos o `punteado` se dibujan discontinuos.

`--comprobar` revisa intersecciones de cajas (incluidas etiquetas y celdas)
y límites del texto con una estimación conservadora para fuente monoespaciada.
Ante errores devuelve 1 y enumera los problemas. No es un motor tipográfico:
el aspecto de fuentes de sustitución y los cruces entre cables requieren
revisión visual. El diagrama grande debe abrirse con zoom; los recortes ayudan.

`--redactar` sanea antes de componer: dominios propios, IPv4/IPv6 públicas,
MAC, campos de serie/SSID y campos de conexión o secretos conocidos. Conserva
IPv4 RFC1918 y ULA IPv6. Los campos ssh/web nunca se imprimen en las tarjetas.
No se exporta el JSON completo como metadatos. Los campos que se muestran
siguen siendo texto libre: revisar siempre antes de compartir. Utilizar una
carpeta de salida distinta para cada variante, para separar sus artefactos.
