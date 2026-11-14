#!/bin/bash
# Actualiza expuesto.json del panel (lectura del VPS) y avisa a Nelson por la oficina: al terminar, y de forma destacada si aparece algo nuevo sin catalogar.
set -uo pipefail
AQUI=$(cd "$(dirname "$0")" && pwd); D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
aviso() { python3 - "$1" <<'PY'
import sys; sys.path.insert(0, "/home/xnoxos/agentes/oficina")
import aviso; aviso.enviar("oficina", sys.argv[1])
PY
}
fallo() { aviso "⚠️ Exposición a Internet: no se pudo actualizar ($1). Revisar expuesto-actualizar.service."; exit 1; }
ssh -n -o BatchMode=yes -o ConnectTimeout=8 panel 'cat /opt/infra-panel/datos/topologia.json' > "$D/topo.json" || fallo "no leo la topología del panel"
ssh -n -o BatchMode=yes -o ConnectTimeout=8 panel 'cat /opt/infra-panel/datos/expuesto.json 2>/dev/null' > "$D/antes.json" || echo '{}' > "$D/antes.json"
python3 "$AQUI/expuesto.py" --topologia "$D/topo.json" --salida "$D/expuesto.json" > "$D/log.txt" 2>&1 || fallo "no leo el VPS"
scp -q "$D/expuesto.json" panel:/tmp/expuesto.json && ssh -n panel 'install -o panel -g panel -m 644 /tmp/expuesto.json /opt/infra-panel/datos/expuesto.json && rm /tmp/expuesto.json' || fallo "no subo el fichero al panel"
RES=$(python3 - "$D/antes.json" "$D/expuesto.json" <<'PY'
import json, sys
try: a = {e["id"] for e in json.load(open(sys.argv[1])).get("entradas", [])}
except Exception: a = set()
d = json.load(open(sys.argv[2])); b = {e["id"] for e in d["entradas"]}
partes = [f"✅ Exposición a Internet actualizada: {len(b)} entradas"]
if a and a != b: partes.append(f"CAMBIÓ: +{sorted(b - a) or '—'} −{sorted(a - b) or '—'}")
if d["sin_catalogar"]: partes.insert(0, f"⚠️ DOMINIO NUEVO SIN CATALOGAR en el VPS: {', '.join(d['sin_catalogar'])}.")
print(" · ".join(partes))
PY
)
aviso "$RES"
echo "$RES"
