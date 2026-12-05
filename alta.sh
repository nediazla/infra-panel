#!/bin/bash
# Da de alta (o reinstala) el agente en un equipo y lo registra en el panel.
#   ./alta.sh <nombre>            nombre = alias SSH (o "work" para este equipo)
# En equipos donde sudo pide contraseña te la pedirá.
set -euo pipefail
NOMBRE=${1:?uso: alta.sh <nombre>}
BASE=$(dirname "$(readlink -f "$0")")
PANEL=${PANEL:-http://192.168.1.150:8095}
BIN="$BASE/agente-rs/target/x86_64-unknown-linux-musl/release/infra-agente"
[ -x "$BIN" ] || { echo "falta $BIN: cd agente-rs && cargo build --release --target x86_64-unknown-linux-musl"; exit 1; }

# token: se reutiliza si ya existe. Los tokens viven en el panel (LXC 110 de dl380, alias ssh "panel")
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
    T=$(mktemp -d); cp "$BASE/agente/instalar.sh" "$BIN" "$T/"
    R=0; sudo bash "$T/instalar.sh" "$NOMBRE" "$TOKEN" "$PANEL" || R=$?; rm -rf "$T"
    exit $R
fi

TMP=/tmp/infra-agente-$$
ssh "$NOMBRE" "mkdir -p $TMP"
scp -q "$BASE/agente/instalar.sh" "$BIN" "$NOMBRE:$TMP/"
USUARIO=$(ssh "$NOMBRE" whoami)
if [ "$USUARIO" = root ]; then
    ssh "$NOMBRE" "bash $TMP/instalar.sh '$NOMBRE' '$TOKEN' '$PANEL'; r=\$?; rm -rf $TMP; exit \$r"
else
    ssh -t "$NOMBRE" "sudo bash $TMP/instalar.sh '$NOMBRE' '$TOKEN' '$PANEL'; r=\$?; rm -rf $TMP; exit \$r"
fi
