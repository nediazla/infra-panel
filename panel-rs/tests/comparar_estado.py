#!/usr/bin/env python3
"""Compara estado() del servidor.py con el del binario Rust sobre los mismos datos.

Uso: comparar_estado.py DATOS FIJO.json AHORA [BINARIO]
  DATOS     carpeta con topologia.json, servicios.json, ...
  FIJO      estado en memoria: {"reportes","pings","snmp","ilo","scrutiny","unifi","serv_estado"}
  AHORA     segundos Unix fijos para los dos
Sale con 0 si el JSON es idéntico (mismos valores y tipos; el orden de claves se avisa aparte).
"""
import json, os, subprocess, sys
from pathlib import Path
from unittest.mock import patch

datos, fijo_ruta, ahora = sys.argv[1], sys.argv[2], float(sys.argv[3])
raiz = Path(__file__).resolve().parents[2]
binario = sys.argv[4] if len(sys.argv) > 4 else str(raiz / "panel-rs/target/debug/infra-panel")
os.environ["DATOS"] = datos
sys.path.insert(0, str(raiz / "panel"))
import servidor  # noqa: E402

fijo = json.load(open(fijo_ruta))
u = fijo.get("unifi", {})
servidor.unifi_clientes.update(macs=set(u.get("macs", [])), ips=set(u.get("ips", [])), lista=u.get("lista", []), ts=u.get("ts", 0))
with patch.object(servidor, "reportes", fijo.get("reportes", {})), patch.object(servidor, "pings", fijo.get("pings", {})), \
     patch.object(servidor, "snmp", fijo.get("snmp", {})), patch.object(servidor, "ilo", fijo.get("ilo", {})), \
     patch.object(servidor, "scrutiny", fijo.get("scrutiny", {})), patch.object(servidor, "serv_estado", fijo.get("serv_estado", {})), \
     patch.object(servidor.time, "time", return_value=ahora):
    py = json.loads(json.dumps(servidor.estado()))

salida = subprocess.run([binario, "--estado-fijo", fijo_ruta, "--ahora", str(ahora)], capture_output=True, text=True,
                        env=dict(os.environ, DATOS=datos))
if salida.returncode != 0:
    sys.exit("el binario falló: " + salida.stderr)
rs = json.loads(salida.stdout)

def diferencias(a, b, ruta="$"):
    if type(a) is not type(b):
        yield f"{ruta}: tipo {type(a).__name__} {a!r:.80} != {type(b).__name__} {b!r:.80}"
    elif isinstance(a, dict):
        for k in a.keys() | b.keys():
            if k not in a or k not in b:
                yield f"{ruta}.{k}: solo en {'python' if k in a else 'rust'}"
            else:
                yield from diferencias(a[k], b[k], f"{ruta}.{k}")
        if list(a) != list(b) and a.keys() == b.keys():
            yield f"ORDEN {ruta}: {list(a)} != {list(b)}"
    elif isinstance(a, list):
        if len(a) != len(b):
            yield f"{ruta}: {len(a)} elementos != {len(b)}"
        for i, (x, y) in enumerate(zip(a, b)):
            yield from diferencias(x, y, f"{ruta}[{i}]")
    elif a != b:
        yield f"{ruta}: {a!r:.80} != {b!r:.80}"

d = list(diferencias(py, rs))
graves = [x for x in d if not x.startswith("ORDEN")]
for x in d[:40]:
    print(x)
print(f"{len(py['nodos'])} nodos, {len(graves)} diferencias, {len(d) - len(graves)} de orden")
sys.exit(1 if graves else 0)
