#!/bin/bash
# Instala/actualiza el agente en este equipo. Uso (root): instalar.sh <nombre> <token> <url-panel>
# Si junto a este script está el binario «infra-agente» (Rust) se instala ese; con AGENTE=py, o sin binario, el .py.
# DRY=1: solo muestra qué instalaría y la unidad, sin tocar nada.
set -euo pipefail
NOMBRE=${1:?nombre}; TOKEN=${2:?token}; PANEL=${3:?url del panel}
DIR=$(dirname "$(readlink -f "$0")")
LIB=/usr/local/lib/infra-agente

# El binario solo se elige si de verdad funciona aquí (genera un reporte); si no, el .py.
# (Se captura la salida entera: con pipefail, «| grep -q» podría cortar al binario con SIGPIPE.)
PRUEBA=""
if [ -x "$DIR/infra-agente" ] && [ "${AGENTE:-}" != py ]; then
    PRUEBA=$(timeout 60 "$DIR/infra-agente" --una-vez 2>/dev/null || true)
fi
if [[ "$PRUEBA" == *'"agente"'* ]]; then
    FICHERO=infra-agente; EXEC="$LIB/infra-agente"; MEMORIA=64M
else
    [ -x "$DIR/infra-agente" ] && [ "${AGENTE:-}" != py ] && echo "aviso: el binario Rust no funciona en este equipo; se instala el .py"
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
    [ "$FICHERO" = infra-agente.py ] || echo "instalaría $DIR/infra-agente.py en $LIB/infra-agente.py (vuelta atrás)"
    echo "$UNIDAD"
    [ "${FALLO_ARRANQUE:-}" = 1 ] && echo "si no arranca: restauraría la unidad anterior"
    exit 0
fi

[ "$(id -u)" = 0 ] || { echo "ejecutar como root"; exit 1; }
[ "$FICHERO" = infra-agente ] || command -v python3 >/dev/null || { echo "falta python3"; exit 1; }

UNIT=/etc/systemd/system/infra-agente.service
install -d -m 755 "$LIB"
install -m 755 "$DIR/$FICHERO" "$LIB/$FICHERO"
[ "$FICHERO" = infra-agente.py ] || [ ! -f "$DIR/infra-agente.py" ] || install -m 755 "$DIR/infra-agente.py" "$LIB/infra-agente.py"
# Copia de lo anterior para restaurarlo si el agente nuevo no arranca.
[ -f "$UNIT" ] && cp -p "$UNIT" "$UNIT.anterior"
[ -f /etc/infra-agente.conf ] && cp -p /etc/infra-agente.conf /etc/infra-agente.conf.anterior
umask 077
printf 'PANEL=%s\nTOKEN=%s\nNOMBRE=%s\n' "$PANEL" "$TOKEN" "$NOMBRE" > /etc/infra-agente.conf
umask 022
echo "$UNIDAD" > "$UNIT"
systemctl daemon-reload
systemctl enable infra-agente >/dev/null 2>&1
systemctl restart infra-agente
sleep 5
if ! systemctl is-active --quiet infra-agente; then
    echo "el agente nuevo no arranca:"; journalctl -u infra-agente -n 5 --no-pager || true
    if [ -f "$UNIT.anterior" ]; then
        echo "restaurando la unidad anterior"
        mv "$UNIT.anterior" "$UNIT"
        [ -f /etc/infra-agente.conf.anterior ] && mv /etc/infra-agente.conf.anterior /etc/infra-agente.conf
        systemctl daemon-reload; systemctl restart infra-agente
    fi
    exit 1
fi
systemctl is-active infra-agente
