#!/bin/bash
# Instala/actualiza el agente (binario Rust «infra-agente», junto a este script). Uso (root): instalar.sh <nombre> <token> <url-panel>
# Antes de tocar nada comprueba que el binario funciona aquí; si el agente nuevo no arranca, restaura la unidad anterior.
# DRY=1: solo muestra qué haría, sin tocar nada.
set -euo pipefail
NOMBRE=${1:?nombre}; TOKEN=${2:?token}; PANEL=${3:?url del panel}
DIR=$(dirname "$(readlink -f "$0")")
LIB=/usr/local/lib/infra-agente
UNIT=/etc/systemd/system/infra-agente.service

[ -x "$DIR/infra-agente" ] || { echo "falta el binario $DIR/infra-agente (compilar agente-rs)"; exit 1; }
# Se captura la salida entera: con pipefail, «| grep -q» podría cortar al binario con SIGPIPE.
PRUEBA=$(timeout 60 "$DIR/infra-agente" --una-vez 2>/dev/null || true)
[[ "$PRUEBA" == *'"agente"'* ]] || { echo "el binario no funciona en este equipo; no se cambia nada"; exit 1; }

UNIDAD="[Unit]
Description=Agente del panel de infraestructura
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=$LIB/infra-agente
Restart=always
RestartSec=10
Nice=10
# El tope incluye los procesos hijos (qm/pct config en Proxmox gastan decenas de MB); el agente solo ~1 MB.
CPUQuota=25%
MemoryMax=400M

[Install]
WantedBy=multi-user.target"

if [ "${DRY:-}" = 1 ]; then
    echo "instalaría $DIR/infra-agente en $LIB/infra-agente"
    echo "$UNIDAD"
    echo "si arranca: borraría $LIB/infra-agente.py y las copias .anterior"
    exit 0
fi

[ "$(id -u)" = 0 ] || { echo "ejecutar como root"; exit 1; }
install -d -m 755 "$LIB"
install -m 755 "$DIR/infra-agente" "$LIB/infra-agente"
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
# Arranca: fuera el agente en Python y las copias.
rm -f "$LIB/infra-agente.py" "$UNIT.anterior" /etc/infra-agente.conf.anterior
systemctl is-active infra-agente
