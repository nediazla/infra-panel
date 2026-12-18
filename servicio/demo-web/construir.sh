#!/bin/sh
# Monta la demo pública: web real del panel + demo-api.js + datos.json (captura de generar.py + simulador).
# Uso: construir.sh <carpeta_captura> <salida>
set -e
C=$1; O=$2; R=$(dirname "$0")/../..
rm -rf "$O"; mkdir -p "$O"
cp -r "$R/panel/web/." "$O/"; find "$O" -name '*.bak*' -delete
# fondo propio (nd2-1); la foto de casa y el resto de fondos no van en la demo pública
cp "$R/panel/web/fondos/fondo-1.webp" "$O/fondo.webp"; rm -rf "$O/fondos" "$O"/*.bak* "$O/logo-nd2tech.png.bak" 2>/dev/null || true
cp "$(dirname "$0")/demo-api.js" "$O/"
python3 - "$C" "$O" <<'PY'
import json,sys,re;C,O=sys.argv[1:]
d={k:json.load(open(f"{C}/{k}.json")) for k in ["estado","perfil","ajustes"]}
d["ajustes"]["correo"]={"host":"smtp.logistica-demo.example","puerto":587,"tls":False,"usuario":"avisos@logistica-demo.example","remitente":"Avisos <avisos@logistica-demo.example>","destinos":{"critico":"it@logistica-demo.example","aviso":"it@logistica-demo.example","info":""}}
d["ajustes"]["activo"]=True
d["ajustes"]["usuarios"]=[{"nombre":"admin","rol":"admin"},{"nombre":"sistemas","rol":"operador"},{"nombre":"direccion","rol":"lector"}]
for k in ("wazuh","scrutiny"): d["perfil"].pop(k,None)
json.dump(d,open(f"{O}/datos.json","w"),separators=(",",":"),ensure_ascii=False)
p=f"{O}/index.html"; s=open(p).read()
s=s.replace('<script src="redes.js">','<script src="demo-api.js"></script>\n<script src="redes.js">',1)
s=s.replace("</head>",'<meta name="robots" content="noindex"><style>#salir{display:none!important}</style>\n</head>',1)
open(p,"w").write(s)
PY
# el app.js lleva ejemplos de la red de casa (vista Accesos/SNMP, oculta en la demo): fuera las IPs
sed -i "s/192\.168\.1\./10.10.0./g" "$O"/*.js
! grep -rl "192\.168\.1\." "$O" || { echo "quedan IPs de casa"; exit 1; }
echo "demo en $O"
