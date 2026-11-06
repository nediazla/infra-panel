#!/bin/bash
# Da de alta (o reinstala) el agente en un equipo y lo registra en el panel.
#   ./alta.sh <nombre>            nombre = alias SSH (o "work" para este equipo)
# En equipos donde sudo pide contraseña te la pedirá.
set -euo pipefail
NOMBRE=${1:?uso: alta.sh <nombre>}
BASE=$(dirname "$(readlink -f "$0")")
PANEL=${PANEL:-http://192.168.1.150:8095}

# token: se reutiliza si ya existe. Los tokens viven en el panel (LXC 110 de proxmox1, alias ssh "panel")
TOKEN=$(ssh panel python3 - /opt/infra-panel/datos/agentes.json "$NOMBRE" <<'EOF'
import json, os, secrets, sys
ruta, nombre = sys.argv[1:]
datos = json.load(open(ruta)) if os.path.exists(ruta) else {}
if nombre not in datos:
    datos[nombre] = secrets.token_urlsafe(32)
    tmp = ruta + ".tmp"
    with open(tmp, "w") as f:
        json.dump(datos, f, indent=1)
    os.chmod(tmp, 0o600)
    os.replace(tmp, ruta)
    os.system(f"chown panel:panel {ruta}")
print(datos[nombre])
EOF
)

if [ "$NOMBRE" = "$(hostname)" ]; then
    sudo bash "$BASE/agente/instalar.sh" "$NOMBRE" "$TOKEN" "$PANEL"
    exit
fi

TMP=/tmp/infra-agente-$$
ssh "$NOMBRE" "mkdir -p $TMP"
scp -q "$BASE/agente/infra-agente.py" "$BASE/agente/instalar.sh" "$NOMBRE:$TMP/"
USUARIO=$(ssh "$NOMBRE" whoami)
if [ "$USUARIO" = root ]; then
    ssh "$NOMBRE" "bash $TMP/instalar.sh '$NOMBRE' '$TOKEN' '$PANEL'; rm -rf $TMP"
else
    ssh -t "$NOMBRE" "sudo bash $TMP/instalar.sh '$NOMBRE' '$TOKEN' '$PANEL'; rm -rf $TMP"
fi
