#!/bin/bash
# Encendido/apagado de los portátiles Proxmox (se ejecuta en work).
# uso: proxmox.sh proxmox1|proxmox2 estado | encender | apagar
#   encender: paquete Wake-on-LAN desde work (la nic0 del host debe tener «Wake-on: g»)
#   apagar:   ordenado — Proxmox apaga sus VMs y luego el host
# OJO: proxmox2 lleva la VM vpn; apagarlo desde fuera te deja sin acceso a casa.
set -uo pipefail
declare -A IP=([proxmox1]=192.168.1.130 [proxmox2]=192.168.1.131)
declare -A MAC=([proxmox1]=f8:b4:6a:bf:dd:d0 [proxmox2]=b0:0c:d1:69:4f:04)
h=${1:-}; [ -n "${IP[$h]:-}" ] || { echo "uso: $0 proxmox1|proxmox2 estado|encender|apagar"; exit 1; }

wol() {
  python3 - "$1" <<'EOF'
import socket, sys
mac = bytes.fromhex(sys.argv[1].replace(":", ""))
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
for _ in range(3):
    for dest in ("192.168.1.255", "255.255.255.255"):
        s.sendto(b"\xff" * 6 + mac * 16, (dest, 9))
EOF
}

case ${2:-estado} in
  estado)
    ping -c1 -W2 "${IP[$h]}" >/dev/null && echo "encendido" || echo "apagado" ;;
  encender)
    wol "${MAC[$h]}" && echo "Wake-on-LAN enviado (arranca en ~1-2 min)" ;;
  apagar)
    if [ "$h" = proxmox2 ] && [ "${3:-}" != "--si" ]; then
      echo "proxmox2 lleva la VPN: si estás fuera perderás el acceso. Repite con: $0 proxmox2 apagar --si"; exit 1
    fi
    ssh -o ConnectTimeout=8 "$h" 'nohup sh -c "sleep 2; shutdown -h now" >/dev/null 2>&1 &' && echo "apagando (VMs y luego el host)" ;;
  *) echo "uso: $0 proxmox1|proxmox2 estado|encender|apagar"; exit 1 ;;
esac
