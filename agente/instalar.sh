#!/bin/bash
# Instala/actualiza el agente en este equipo. Uso (root): instalar.sh <nombre> <token> <url-panel>
set -euo pipefail
NOMBRE=${1:?nombre}; TOKEN=${2:?token}; PANEL=${3:?url del panel}
DIR=$(dirname "$(readlink -f "$0")")
[ "$(id -u)" = 0 ] || { echo "ejecutar como root"; exit 1; }
command -v python3 >/dev/null || { echo "falta python3"; exit 1; }

install -d -m 755 /usr/local/lib/infra-agente
install -m 755 "$DIR/infra-agente.py" /usr/local/lib/infra-agente/infra-agente.py
umask 077
printf 'PANEL=%s\nTOKEN=%s\nNOMBRE=%s\n' "$PANEL" "$TOKEN" "$NOMBRE" > /etc/infra-agente.conf
cat > /etc/systemd/system/infra-agente.service <<'EOF'
[Unit]
Description=Agente del panel de infraestructura
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/bin/python3 /usr/local/lib/infra-agente/infra-agente.py
Restart=always
RestartSec=10
Nice=10
CPUQuota=25%
MemoryMax=400M

[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable infra-agente >/dev/null 2>&1
systemctl restart infra-agente
sleep 3
systemctl is-active infra-agente
