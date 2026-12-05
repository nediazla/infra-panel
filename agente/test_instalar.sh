#!/bin/bash
# Prueba qué instala instalar.sh (DRY=1: no toca nada ni pide root).
set -u
DIR=$(dirname "$(readlink -f "$0")")
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
cp "$DIR/instalar.sh" "$T/"
fallos=0
comprobar() { # descripción, salida, texto esperado
    if grep -q -- "$3" <<<"$2"; then echo "ok   $1"; else echo "FALLO $1 (esperaba: $3)"; echo "$2" | sed 's/^/     /'; fallos=1; fi
}
no_contiene() { # descripción, salida, texto que NO debe salir
    if grep -q -- "$3" <<<"$2"; then echo "FALLO $1 (no debía salir: $3)"; fallos=1; else echo "ok   $1"; fi
}
s=$(DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); r=$?
comprobar "sin binario → error" "$s" "falta el binario"
[ $r != 0 ] && echo "ok   sin binario → sale con error" || { echo "FALLO sin binario → sale con 0"; fallos=1; }
printf '#!/bin/sh\nexit 1\n' > "$T/infra-agente"; chmod +x "$T/infra-agente"
s=$(DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); r=$?
comprobar "binario que no arranca → error" "$s" "no funciona en este equipo"
[ $r != 0 ] && echo "ok   binario que no arranca → sale con error" || { echo "FALLO binario roto → sale con 0"; fallos=1; }
printf '#!/bin/sh\n[ "$1" = --una-vez ] && echo "{\\"agente\\": \\"2.0-rs\\"}"\n' > "$T/infra-agente"
s=$(DRY=1 bash "$T/instalar.sh" n t http://p 2>&1)
comprobar "con binario → Rust" "$s" "ExecStart=/usr/local/lib/infra-agente/infra-agente$"
comprobar "con binario → MemoryMax=400M (qm/pct config cuentan en el cgroup)" "$s" "MemoryMax=400M"
comprobar "con binario → borra el .py viejo al arrancar" "$s" "borraría .*infra-agente.py"
no_contiene "sin rastro de python3" "$s" "python3"
bash -n "$DIR/instalar.sh" && bash -n "$DIR/../alta.sh" && echo "ok   sintaxis" || fallos=1
exit $fallos
