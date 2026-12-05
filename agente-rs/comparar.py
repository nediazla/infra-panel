#!/usr/bin/env python3
"""Compara el reporte del agente Python con el del agente Rust (mismas claves y tipos).

  comparar.py --py [ruta-al-infra-agente.py]   imprime el reporte del .py sin enviarlo
  comparar.py A.json B.json                    lista las diferencias de forma (claves y tipos)
"""
import importlib.util
import json
import os
import sys
import time


def reporte_py(ruta):
    spec = importlib.util.spec_from_file_location("infra_agente", ruta)
    a = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(a)
    fija = a.info_fija()
    cpu, red = a.Cpu(), a.Red()
    time.sleep(2)
    uso, iowait = cpu.uso()
    r = dict(fija, nombre=fija["hostname"], ts=int(time.time()),
             uptime=int(float(a.leer("/proc/uptime", "0").split()[0])),
             cpu=uso, iowait=iowait, carga=[round(x, 2) for x in os.getloadavg()],
             memoria=a.memoria(), discos=a.discos(), red=red.tasas(), ips=a.ips(),
             temperaturas=a.temperaturas(), servicios=a.servicios(), docker=a.docker(),
             proxmox=a.proxmox(), actualizaciones=a.ACT, vecinos=None)
    g = a.gpus()
    if g is not None:
        r["gpus"] = g
    return r


def tipo(v):
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, (int, float)):
        return "número"
    return type(v).__name__


def forma(a, b, ruta="$", difs=None):
    difs = [] if difs is None else difs
    if a is None or b is None:
        if (a is None) != (b is None):
            difs.append(f"{ruta}: {tipo(a)} ≠ {tipo(b)}")
        return difs
    if tipo(a) != tipo(b):
        difs.append(f"{ruta}: {tipo(a)} ≠ {tipo(b)}")
    elif isinstance(a, dict):
        for k in sorted(set(a) | set(b)):
            if k not in a or k not in b:
                difs.append(f"{ruta}.{k}: solo en {'A' if k in a else 'B'}")
            else:
                forma(a[k], b[k], f"{ruta}.{k}", difs)
    elif isinstance(a, list) and a and b:
        forma(a[0], b[0], f"{ruta}[0]", difs)
    return difs


if __name__ == "__main__":
    if sys.argv[1:2] == ["--py"]:
        ruta = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(__file__), "..", "agente", "infra-agente.py")
        print(json.dumps(reporte_py(ruta), indent=1))
        sys.exit(0)
    a, b = (json.load(open(p)) for p in sys.argv[1:3])
    difs = forma(a, b)
    print("\n".join(difs) if difs else "sin diferencias de forma")
    sys.exit(1 if difs else 0)
