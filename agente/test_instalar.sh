#!/bin/bash
# Prueba qué instala instalar.sh (DRY=1: no toca nada ni pide root).
set -u
DIR=$(dirname "$(readlink -f "$0")")
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
cp "$DIR/instalar.sh" "$DIR/infra-agente.py" "$T/"
fallos=0
comprobar() { # descripción, salida, texto esperado
    if grep -q -- "$3" <<<"$2"; then echo "ok   $1"; else echo "FALLO $1 (esperaba: $3)"; echo "$2" | sed 's/^/     /'; fallos=1; fi
}
s=$(DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); comprobar "sin binario → .py" "$s" "ExecStart=/usr/bin/python3 /usr/local/lib/infra-agente/infra-agente.py"
printf '#!/bin/sh\nexit 1\n' > "$T/infra-agente"; chmod +x "$T/infra-agente"
s=$(DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); comprobar "binario que no arranca → .py" "$s" "ExecStart=/usr/bin/python3"
comprobar "binario que no arranca → aviso" "$s" "no funciona en este equipo"
printf '#!/bin/sh\n[ "$1" = --una-vez ] && echo "{\\"agente\\": \\"2.0-rs\\"}"\n' > "$T/infra-agente"
s=$(DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); comprobar "con binario → Rust" "$s" "ExecStart=/usr/local/lib/infra-agente/infra-agente$"
comprobar "con binario → también deja el .py" "$s" "instalaría .*infra-agente.py"
comprobar "con binario → MemoryMax=64M" "$s" "MemoryMax=64M"
s=$(AGENTE=py DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); comprobar "AGENTE=py → .py" "$s" "ExecStart=/usr/bin/python3"
comprobar "AGENTE=py → MemoryMax=400M" "$s" "MemoryMax=400M"
s=$(cd "$T" && FALLO_ARRANQUE=1 DRY=1 bash "$T/instalar.sh" n t http://p 2>&1); comprobar "arranque fallido → restaura" "$s" "restauraría la unidad anterior"
bash -n "$DIR/instalar.sh" && bash -n "$DIR/../alta.sh" && echo "ok   sintaxis" || fallos=1
exit $fallos
