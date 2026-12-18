#!/bin/bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
. /etc/os-release
[[ $EUID == 0 && $ID == debian && $VERSION_ID =~ ^1[23]$ ]] || { echo "Se necesita root en Debian 12 o 13"; exit 1; }
base=/opt/infra-panel
bin=../panel-rs/target/release/infra-panel
[[ -x $bin && ! -e $base && ! -e /etc/systemd/system/infra-panel.service ]] || { echo "Falta el binario o ya existe una instalación"; exit 1; }
read -rp 'Administrador [admin] ' nombre
read -rsp 'Clave ' clave; echo
read -rsp 'Repite la clave ' otra; echo
[[ -n $clave && $clave == "$otra" ]] || { echo 'Clave vacía o distinta'; exit 1; }
apt-get update
apt-get install -y iputils-ping procps ca-certificates
id panel >/dev/null 2>&1 || useradd --system --user-group --home-dir "$base" --shell /usr/sbin/nologin panel
install -d "$base"/{bin,web/fondos}
install -m755 "$bin" "$base/bin/"
install -m644 ../panel/web/*.{js,html,css,png} "$base/web/"
install -m644 ../panel/web/fondos/fondo-*.webp "$base/web/fondos/"
install -d -m700 -o panel -g panel "$base/datos"
install -m600 -o panel -g panel plantilla/*.json "$base/datos/"
printf '%s\n' "$clave" | runuser -u panel -- env DATOS="$base/datos" "$base/bin/infra-panel" --preparar "${nombre:-admin}"
unset clave otra
gid=$(id -g panel)
read -r bajo alto < /proc/sys/net/ipv4/ping_group_range
if ((gid < bajo || gid > alto)); then
  if ((bajo > alto)); then bajo=$gid; alto=$gid; fi
  printf 'net.ipv4.ping_group_range = %d %d\n' "$((gid<bajo?gid:bajo))" "$((gid>alto?gid:alto))" >/etc/sysctl.d/90-infra-panel.conf
  sysctl -p /etc/sysctl.d/90-infra-panel.conf
fi
install -m644 infra-panel.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now infra-panel
