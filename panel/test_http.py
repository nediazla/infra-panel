#!/usr/bin/env python3
"""Prueba por HTTP del servidor del panel, la misma contra servidor.py y contra el binario Rust.

Uso: python3 panel/test_http.py py|rs [BINARIO]
Arranca el servidor elegido en un puerto libre con un DATOS temporal y comprueba el contrato de la API.
"""
import json, os, socket, subprocess, sys, tempfile, time, urllib.request, urllib.error
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
cual = sys.argv[1] if len(sys.argv) > 1 else "py"
binario = sys.argv[2] if len(sys.argv) > 2 else str(RAIZ / "panel-rs/target/debug/infra-panel")
CLAVE = "clave-de-prueba"


def puerto_libre():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


datos = tempfile.mkdtemp(prefix="panel-test-")
json.dump({"work": "tok-work", "agentes": "tok-radar", "wazuh": "tok-wazuh"}, open(os.path.join(datos, "agentes.json"), "w"))
json.dump({"nodos": [{"id": "work", "nombre": "work", "tipo": "servidor", "agente": True}], "enlaces": []},
          open(os.path.join(datos, "topologia.json"), "w"))
puerto = puerto_libre()
env = dict(os.environ, DATOS=datos, PUERTO=str(puerto), CLAVE_INICIAL=CLAVE, WEB=str(RAIZ / "panel/web"),
           SEGURIDAD_URL="http://127.0.0.1:9", SCRUTINY_URL="http://127.0.0.1:9")
cmd = ["python3", str(RAIZ / "panel/servidor.py")] if cual == "py" else [binario]
proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
BASE = f"http://127.0.0.1:{puerto}"
fallos = []


def pedir(metodo, ruta, cuerpo=None, cab=None):
    datos_b = json.dumps(cuerpo).encode() if isinstance(cuerpo, (dict, list)) else (cuerpo.encode() if cuerpo else None)
    req = urllib.request.Request(BASE + ruta, data=datos_b, method=metodo, headers=cab or {})
    try:
        with urllib.request.urlopen(req, timeout=10) as r:
            return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


def comprobar(nombre, cond):
    if not cond:
        fallos.append(nombre)
    print(("ok   " if cond else "FALLO"), nombre)


try:
    for _ in range(200):
        try:
            socket.create_connection(("127.0.0.1", puerto), timeout=0.2).close()
            break
        except OSError:
            time.sleep(0.1)
    c, h, b = pedir("POST", "/api/login", {"clave": "mala"})
    comprobar("login malo 403", c == 403)
    c, h, b = pedir("POST", "/api/login", {"clave": CLAVE})
    cookie = (h.get("Set-Cookie") or "").split(";")[0]
    comprobar("login bueno 200 + cookie", c == 200 and cookie.startswith("infra_sesion=") and "HttpOnly" in h.get("Set-Cookie", ""))
    sesion = {"Cookie": cookie}
    comprobar("estado sin sesión 401", pedir("GET", "/api/estado")[0] == 401)
    comprobar("estado con cookie falsa 401", pedir("GET", "/api/estado", cab={"Cookie": "infra_sesion=1.ab"})[0] == 401)
    rep = {"cpu": 12.5, "memoria": {"usada": 1, "total": 4}, "discos": [{"punto": "/", "usado": 1, "total": 2}],
           "red": [{"rx": 1, "tx": 2}], "servicios": [], "actualizaciones": {}, "temperaturas": [], "so": "Arch"}
    comprobar("reporte sin token 401", pedir("POST", "/api/reporte", rep)[0] == 401)
    comprobar("reporte token malo 401", pedir("POST", "/api/reporte", rep, {"Authorization": "Bearer x"})[0] == 401)
    gpu_mala = dict(rep, gpus=[{"nombre": "T4", "util": True}])
    comprobar("reporte GPU inválida 400", pedir("POST", "/api/reporte", gpu_mala, {"Authorization": "Bearer tok-work"})[0] == 400)
    c, h, b = pedir("POST", "/api/reporte", rep, {"Authorization": "Bearer tok-work"})
    comprobar("reporte válido 200", c == 200 and json.loads(b) == {"ok": True})
    c, h, b = pedir("GET", "/api/estado", cab=sesion)
    e = json.loads(b) if c == 200 else {}
    comprobar("estado 200 y claves", c == 200 and list(e) == ["ts", "nodos", "enlaces", "redes", "resumen", "servicios", "wazuh", "expuesto"])
    work = next((n for n in e.get("nodos", []) if n["id"] == "work"), {})
    comprobar("estado: work en línea con su reporte", work.get("online") is True and work.get("reporte", {}).get("ip_origen") == "127.0.0.1")
    comprobar("estado: cabecera no-store", h.get("Cache-Control") == "no-store")
    c, h, b = pedir("GET", "/api/historia?host=work&horas=1", cab=sesion)
    hi = json.loads(b) if c == 200 else []
    comprobar("historia de work", c == 200 and len(hi) == 1 and hi[0]["cpu"] == 12.5 and hi[0]["mem"] == 25.0 and hi[0]["disco"] == 50.0)
    c, h, b = pedir("GET", "/api/panorama?horas=1", cab=sesion)
    comprobar("panorama", c == 200 and set(json.loads(b)) == {"paso", "desde", "hasta", "hosts", "resumen"})
    c, h, b = pedir("GET", "/api/red", cab=sesion)
    comprobar("red", c == 200 and json.loads(b) == {"dispositivos": [], "ts": 0, "eventos": []})
    c, h, b = pedir("GET", "/api/servicios_historia", cab=sesion)
    comprobar("servicios_historia", c == 200 and json.loads(b) == {"uptime": {}, "eventos": []})
    c, h, b = pedir("GET", "/api/versiones", cab={"Authorization": "Bearer tok-radar"})
    v = json.loads(b) if c == 200 else {}
    comprobar("versiones con token", c == 200 and v.get("work", {}).get("so") == "Arch" and v["work"]["docker"] == [])
    comprobar("versiones con otro token 401", pedir("GET", "/api/versiones", cab={"Authorization": "Bearer tok-work"})[0] == 401)
    c, h, b = pedir("POST", "/api/wazuh", {"alertas": 3}, {"Authorization": "Bearer tok-wazuh"})
    comprobar("wazuh 200", c == 200)
    c, h, b = pedir("GET", "/api/estado", cab=sesion)
    comprobar("estado lleva el resumen de wazuh", json.loads(b)["wazuh"]["alertas"] == 3)
    c, h, b = pedir("GET", "/index.html")
    comprobar("index.html", c == 200 and h.get("Content-Type") == "text/html; charset=utf-8" and b == (RAIZ / "panel/web/index.html").read_bytes())
    c, h, b = pedir("GET", "/app.js")
    comprobar("app.js", c == 200 and h.get("Content-Type") == "text/javascript")
    comprobar("estático inexistente 404", pedir("GET", "/no-existe.js")[0] == 404)
    comprobar("api inexistente 404", pedir("GET", "/api/nada", cab=sesion)[0] == 404)
    comprobar("seguridad sin sesión 401", pedir("GET", "/seguridad/")[0] == 401)
    comprobar("seguridad con origen caído 502", pedir("GET", "/seguridad/", cab=sesion)[0] == 502)
    c, h, b = pedir("POST", "/api/logout")
    comprobar("logout borra la cookie", c == 200 and "Max-Age=0" in h.get("Set-Cookie", ""))
finally:
    proc.terminate()
    proc.wait(5)
print(f"{cual}: {len(fallos)} fallos")
sys.exit(1 if fallos else 0)
