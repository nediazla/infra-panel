#!/bin/bash
# Instala/actualiza el agente en este equipo. Uso (root): instalar.sh <nombre> <token> <url-panel>
# Si junto a este script está el binario «infra-agente» (Rust) se instala ese; con AGENTE=py, o sin binario, el .py.
# DRY=1: solo muestra qué instalaría y la unidad, sin tocar nada.
set -euo pipefail
NOMBRE=${1:?nombre}; TOKEN=${2:?token}; PANEL=${3:?url del panel}
DIR=$(dirname "$(readlink -f "$0")")
LIB=/usr/local/lib/infra-agente

if [ -x "$DIR/infra-agente" ] && [ "${AGENTE:-}" != py ]; then
    FICHERO=infra-agente; EXEC="$LIB/infra-agente"; MEMORIA=64M
else
    FICHERO=infra-agente.py; EXEC="/usr/bin/python3 $LIB/infra-agente.py"; MEMORIA=400M
fi
UNIDAD="[Unit]
Description=Agente del panel de infraestructura
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=$EXEC
Restart=always
RestartSec=10
Nice=10
CPUQuota=25%
MemoryMax=$MEMORIA

[Install]
WantedBy=multi-user.target"

if [ "${DRY:-}" = 1 ]; then
    echo "instalaría $DIR/$FICHERO en $LIB/$FICHERO"
    echo "$UNIDAD"
    exit 0
fi

[ "$(id -u)" = 0 ] || { echo "ejecutar como root"; exit 1; }
[ "$FICHERO" = infra-agente ] || command -v python3 >/dev/null || { echo "falta python3"; exit 1; }

install -d -m 755 "$LIB"
install -m 755 "$DIR/$FICHERO" "$LIB/$FICHERO"
umask 077
printf 'PANEL=%s\nTOKEN=%s\nNOMBRE=%s\n' "$PANEL" "$TOKEN" "$NOMBRE" > /etc/infra-agente.conf
umask 022
echo "$UNIDAD" > /etc/systemd/system/infra-agente.service
systemctl daemon-reload
systemctl enable infra-agente >/dev/null 2>&1
systemctl restart infra-agente
sleep 3
systemctl is-active infra-agente
