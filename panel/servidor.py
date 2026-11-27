#!/usr/bin/env python3
"""Panel de infraestructura: recibe reportes de los agentes, hace ping y SNMP, y sirve la web.

Datos en $DATOS (por defecto /datos):
  config.json      clave del panel (hash) y secreto de sesión
  agentes.json     {nombre: token} de cada agente
  topologia.json   nodos y enlaces (se recarga sola al cambiar)
  ilo.json         {ip: {usuario, clave}} de las iLO de HPE (Redfish)
  unifi.key        clave de API (solo lectura) del UniFi: qué equipos van por la WiFi del AP UniFi
  dispositivos.json   registro de todo lo que se ha conectado al AP UniFi (por MAC: nombre, IP, primera/última vez)
  historia.sqlite  métricas para las gráficas
"""
import base64
import hashlib
import hmac
import http.client
import json
import math
import os
import re
import secrets
import socket
import sqlite3
import ssl
import subprocess
import threading
import time
import urllib.request
from datetime import datetime
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

DATOS = os.environ.get("DATOS", "/datos")
WEB = os.path.join(os.path.dirname(os.path.abspath(__file__)), "web")
PUERTO = int(os.environ.get("PUERTO", "8095"))
# App Next.js del panel de seguridad (contenedor en el LXC de Wazuh); solo se alcanza a través del panel
SEGURIDAD_URL = os.environ.get("SEGURIDAD_URL", "http://192.168.1.229:3100")
SCRUTINY_URL = os.environ.get("SCRUTINY_URL", "http://192.168.1.248:8080")   # SMART de discos (CT 130 monitor)
PASA_DE_SEGURIDAD = {"content-type", "cache-control", "etag", "last-modified", "location"}
OFFLINE_S = 95          # sin reporte en este tiempo => caído
RETENCION_DIAS = 30
SESION_H = 24 * 30

VIRTUALES = ("internet", "wifi", "vswitch")   # nodos de agrupación, no equipos
lock = threading.Lock()
reportes = {}           # nombre -> último reporte del agente
pings = {}              # id nodo -> {"ok": bool, "ms": float, "ts": int}
snmp = {}               # id nodo -> datos SNMP
ilo = {}                # id nodo -> datos Redfish de la iLO
scrutiny = {}           # {"ts", "hosts": {host_id: [discos]}} o {"ts", "error"}


# ---------- ficheros con recarga por mtime ----------

class Json:
    def __init__(self, nombre, defecto):
        self.ruta, self.defecto, self.mtime, self.datos = os.path.join(DATOS, nombre), defecto, None, None

    def get(self):
        try:
            m = os.path.getmtime(self.ruta)
        except OSError:
            return self.defecto
        if m != self.mtime:
            with open(self.ruta) as f:
                self.datos, self.mtime = json.load(f), m
        return self.datos

    def guardar(self, datos):
        tmp = self.ruta + ".tmp"
        with open(tmp, "w") as f:
            json.dump(datos, f, indent=1, ensure_ascii=False)
        os.replace(tmp, self.ruta)


CONFIG = Json("config.json", {})
AGENTES = Json("agentes.json", {})
REDES = Json("redes.json", [])
TOPO = Json("topologia.json", {"nodos": [], "enlaces": []})
EXPUESTO = Json("expuesto.json", {"entradas": []})  # lo que está abierto a Internet (lo escribe agente/expuesto.py)
ILO_CRED = Json("ilo.json", {})
SERVICIOS = Json("servicios.json", {"grupos": []})
WAZUH = Json("wazuh_resumen.json", None)   # alertas de las últimas 24 h; lo envía el contenedor wazuh cada 5 min


# ---------- historia ----------

_esquema_listo = False


def db():
    global _esquema_listo
    c = sqlite3.connect(os.path.join(DATOS, "historia.sqlite"), timeout=30)
    if _esquema_listo:
        return c
    # WAL: las lecturas largas (panorama, historia) ya no bloquean a los bucles que escriben
    c.execute("PRAGMA journal_mode=WAL")
    c.execute("CREATE TABLE IF NOT EXISTS m (host TEXT, ts INTEGER, cpu REAL, mem REAL, disco REAL, rx INTEGER, tx INTEGER, ping REAL)")
    c.execute("CREATE INDEX IF NOT EXISTS m_host_ts ON m(host, ts)")
    # resumen general cada minuto (sparklines del inicio) y estado de cada servicio web (uptime y eventos)
    c.execute("CREATE TABLE IF NOT EXISTS resumen (ts INTEGER, online INTEGER, total INTEGER, critico INTEGER, aviso INTEGER, sv_ok INTEGER, sv_total INTEGER)")
    c.execute("CREATE INDEX IF NOT EXISTS resumen_ts ON resumen(ts)")
    c.execute("CREATE TABLE IF NOT EXISTS servicio (ts INTEGER, id TEXT, ok INTEGER, ms REAL)")
    c.execute("CREATE INDEX IF NOT EXISTS servicio_id_ts ON servicio(id, ts)")
    # qué aparece, se va, vuelve o cambia de IP en la red (lo que ve el AP UniFi)
    c.execute("CREATE TABLE IF NOT EXISTS red_evento (ts INTEGER, mac TEXT, tipo TEXT, nombre TEXT, detalle TEXT)")
    c.execute("CREATE INDEX IF NOT EXISTS red_evento_ts ON red_evento(ts)")
    # columnas añadidas después (iLO): consumo y temperatura de entrada
    cols = {f[1] for f in c.execute("PRAGMA table_info(m)")}
    for col in ("watts", "temp", "gpu", "vram", "gpu_temp", "gpu_w"):
        if col not in cols:
            c.execute(f"ALTER TABLE m ADD COLUMN {col} REAL")
    c.commit()
    _esquema_listo = True
    return c


def guardar_muestra(host, cpu=None, mem=None, disco=None, rx=None, tx=None, ping=None, watts=None, temp=None, gpu=None, vram=None, gpu_temp=None, gpu_w=None):
    with db() as c:
        c.execute("INSERT INTO m (host, ts, cpu, mem, disco, rx, tx, ping, watts, temp, gpu, vram, gpu_temp, gpu_w) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                  (host, int(time.time()), cpu, mem, disco, rx, tx, ping, watts, temp, gpu, vram, gpu_temp, gpu_w))


def historia(host, horas):
    desde = int(time.time() - horas * 3600)
    paso = max(30, horas * 3600 // 240)
    with db() as c:
        filas = c.execute(
            "SELECT ts/?*? AS t, AVG(cpu), AVG(mem), AVG(disco), AVG(rx), AVG(tx), AVG(ping), AVG(watts), AVG(temp), AVG(gpu), AVG(vram), AVG(gpu_temp), AVG(gpu_w) FROM m "
            "WHERE host=? AND ts>=? GROUP BY t ORDER BY t", (paso, paso, host, desde)).fetchall()
    return [{"t": f[0], "cpu": f[1], "mem": f[2], "disco": f[3], "rx": f[4], "tx": f[5], "ping": f[6], "watts": f[7], "temp": f[8], "gpu": f[9], "vram": f[10], "gpu_temp": f[11], "gpu_w": f[12]}
            for f in filas]


def panorama(horas):
    """Historial de todos los equipos a la vez (para el dashboard de inicio), en ~120 tramos."""
    desde = int(time.time() - horas * 3600)
    paso = max(60, int(horas * 3600 // 120))
    with db() as c:
        filas = c.execute(
            "SELECT host, ts/?*? AS t, AVG(cpu), AVG(mem), AVG(rx), AVG(tx), AVG(ping), AVG(watts), AVG(temp), AVG(gpu), AVG(vram), AVG(gpu_temp), AVG(gpu_w) FROM m "
            "WHERE ts>=? GROUP BY host, t ORDER BY host, t", (paso, paso, desde)).fetchall()
        res = c.execute("SELECT ts/?*? AS t, AVG(online), AVG(total), AVG(critico), AVG(aviso), AVG(sv_ok), AVG(sv_total) FROM resumen "
                        "WHERE ts>=? GROUP BY t ORDER BY t", (paso, paso, desde)).fetchall()
    hosts = {}
    for h, *v in filas:
        hosts.setdefault(h, []).append(dict(zip(("t", "cpu", "mem", "rx", "tx", "ping", "watts", "temp", "gpu", "vram", "gpu_temp", "gpu_w"), v)))
    resumen = [dict(zip(("t", "online", "total", "critico", "aviso", "sv_ok", "sv_total"), f)) for f in res]
    return {"paso": paso, "desde": desde // paso * paso, "hasta": int(time.time()) // paso * paso, "hosts": hosts, "resumen": resumen}


def persistir_reportes():
    ruta = os.path.join(DATOS, "reportes.json")
    try:
        with open(ruta) as f:
            reportes.update(json.load(f))
    except (OSError, ValueError):
        pass
    while True:
        time.sleep(30)
        with lock:
            copia = dict(reportes)
        with open(ruta + ".tmp", "w") as f:
            json.dump(copia, f)
        os.replace(ruta + ".tmp", ruta)


def limpiar_historia():
    while True:
        with db() as c:
            limite = int(time.time() - RETENCION_DIAS * 86400)
            for tabla in ("m", "resumen", "servicio"):
                c.execute(f"DELETE FROM {tabla} WHERE ts < ?", (limite,))
            c.execute("DELETE FROM red_evento WHERE ts < ?", (int(time.time() - 365 * 86400),))   # el historial de la red, un año
        time.sleep(3600)


# ---------- ping ----------

def hacer_ping(ip, puertos_tcp=()):
    out = subprocess.run(["ping", "-c", "1", "-W", "1", ip], capture_output=True, text=True).stdout
    m = re.search(r"time=([\d.]+)", out)
    if m:
        return float(m.group(1))
    # equipos que bloquean ICMP (Windows, Amazon...): basta con que abra un puerto
    for puerto in puertos_tcp:
        t = time.time()
        try:
            socket.create_connection((ip, puerto), timeout=1.5).close()
            return round((time.time() - t) * 1000, 1)
        except OSError:
            pass
    return None


def bucle_ping():
    with ThreadPoolExecutor(16) as ex:
        while True:
            nodos = [n for n in TOPO.get()["nodos"] if n.get("ip") and n.get("ping", True)]
            for n, ms in zip(nodos, ex.map(lambda n: hacer_ping(n["ip"], n.get("tcp", ())), nodos)):
                pings[n["id"]] = {"ok": ms is not None, "ms": ms, "ts": int(time.time())}
                if not n.get("agente"):
                    guardar_muestra(n["id"], ping=ms)
            time.sleep(30)


# ---------- SNMP (switch / router Cisco) ----------

OID = {
    "descr": "1.3.6.1.2.1.1.1.0", "uptime": "1.3.6.1.2.1.1.3.0", "nombre": "1.3.6.1.2.1.1.5.0",
    "ifName": "1.3.6.1.2.1.31.1.1.1.1", "ifAlias": "1.3.6.1.2.1.31.1.1.1.18", "ifOper": "1.3.6.1.2.1.2.2.1.8",
    "ifAdmin": "1.3.6.1.2.1.2.2.1.7", "ifSpeed": "1.3.6.1.2.1.31.1.1.1.15", "ifIn": "1.3.6.1.2.1.31.1.1.1.6",
    "ifOut": "1.3.6.1.2.1.31.1.1.1.10", "ifErr": "1.3.6.1.2.1.2.2.1.14",
    "cpu1": "1.3.6.1.4.1.9.9.109.1.1.1.1.7", "cpu5": "1.3.6.1.4.1.9.9.109.1.1.1.1.8",
    "memUsada": "1.3.6.1.4.1.9.9.109.1.1.1.1.12", "memLibre": "1.3.6.1.4.1.9.9.109.1.1.1.1.13",
    "memPoolUsada": "1.3.6.1.4.1.9.9.48.1.1.1.5", "memPoolLibre": "1.3.6.1.4.1.9.9.48.1.1.1.6",
    "temp": "1.3.6.1.4.1.9.9.13.1.3.1.3", "poeTotal": "1.3.6.1.2.1.105.1.3.1.1.2", "poeUso": "1.3.6.1.2.1.105.1.3.1.1.4",
    "vlans": "1.3.6.1.4.1.9.9.46.1.3.1.1.2", "fdbPuerto": "1.3.6.1.2.1.17.4.3.1.2", "basePuerto": "1.3.6.1.2.1.17.1.4.1.2",
    "cdpId": "1.3.6.1.4.1.9.9.23.1.2.1.1.6", "cdpPuerto": "1.3.6.1.4.1.9.9.23.1.2.1.1.7",
}


def walk(ip, comunidad, oid):
    out = subprocess.run(["snmpbulkwalk", "-v2c", "-c", comunidad, "-On", "-Oq", "-Ot", "-t", "3", "-r", "1", ip, oid],
                         capture_output=True, text=True, timeout=60).stdout
    res = {}
    for linea in out.splitlines():
        if " " in linea and "No Such" not in linea:
            k, v = linea.split(" ", 1)
            res[k.lstrip(".")[len(oid) + 1:] or "0"] = v.strip().strip('"')
    return res


def leer_snmp(nodo, prev):
    ip, com = nodo["ip"], nodo["snmp"]
    w = lambda k: walk(ip, com, OID[k])
    base = walk(ip, com, "1.3.6.1.2.1.1")
    if not base:
        return {"error": "sin respuesta SNMP", "ts": int(time.time())}
    t = time.time()
    nombres, alias, oper, admin, vel = w("ifName"), w("ifAlias"), w("ifOper"), w("ifAdmin"), w("ifSpeed")
    entrada, salida, errores = w("ifIn"), w("ifOut"), w("ifErr")
    prev_if = {p["idx"]: p for p in (prev or {}).get("puertos", [])}
    dt = t - (prev or {}).get("t", t)
    puertos = []
    for idx, nombre in nombres.items():
        if not re.match(r"(Gi|Te|Fa|Fo|Tw|Ap|Po)", nombre):
            continue
        p = {"idx": idx, "nombre": nombre, "alias": alias.get(idx, ""), "up": oper.get(idx) == "1",
             "admin": admin.get(idx) == "1", "velocidad": int(vel.get(idx, 0) or 0),
             "in": int(entrada.get(idx, 0) or 0), "out": int(salida.get(idx, 0) or 0), "errores": int(errores.get(idx, 0) or 0)}
        ant = prev_if.get(idx)
        if ant and dt > 0:
            p["rx"], p["tx"] = max(0, int((p["in"] - ant["in"]) / dt)), max(0, int((p["out"] - ant["out"]) / dt))
        puertos.append(p)
    # MAC -> puerto (tabla de direcciones por VLAN)
    macs = {}
    base_if = w("basePuerto")
    for vlan in [v.split(".")[-1] for v in w("vlans")] or ["1"]:
        if int(vlan) >= 1002:
            continue
        for k, puerto in walk(ip, f"{com}@{vlan}", OID["fdbPuerto"]).items():
            mac = ":".join(f"{int(x):02x}" for x in k.split("."))
            ifidx = base_if.get(puerto) or walk(ip, f"{com}@{vlan}", OID["basePuerto"]).get(puerto)
            if ifidx and ifidx in nombres:
                macs[mac] = nombres[ifidx]
    cdp_id, cdp_p = w("cdpId"), w("cdpPuerto")
    vecinos = [{"equipo": v, "puerto_remoto": cdp_p.get(k, ""), "puerto": nombres.get(k.split(".")[0], "")}
               for k, v in cdp_id.items()]
    mem_u, mem_l = w("memUsada"), w("memLibre")
    mu, ml = sum(int(x) for x in mem_u.values() if x.isdigit()), sum(int(x) for x in mem_l.values() if x.isdigit())
    if not mu + ml:
        # IOS del 2901 publica RAM en CISCO-MEMORY-POOL-MIB.
        mem_u, mem_l = w("memPoolUsada"), w("memPoolLibre")
        comunes = mem_u.keys() & mem_l.keys()
        pares = [(int(mem_u[k]), int(mem_l[k])) for k in comunes
                 if mem_u[k].isdigit() and mem_l[k].isdigit()]
        mu, ml = sum(u for u, _ in pares), sum(l for _, l in pares)

    cpu5 = [int(x) for x in w("cpu5").values() if x.isdigit()]
    poe_t, poe_u = w("poeTotal"), w("poeUso")
    return {
        "ts": int(t), "t": t, "descr": base.get("1.0", ""), "nombre": base.get("5.0", ""),
        "uptime": int(int(base.get("3.0", "0") or 0) / 100),
        "cpu": max(cpu5) if cpu5 else None, "mem": 100 * mu / (mu + ml) if mu + ml else None,
        "temps": [int(x) for x in w("temp").values() if x.isdigit()],
        "poe": {"total": sum(int(x) for x in poe_t.values() if x.isdigit()),
                "uso": sum(int(x) for x in poe_u.values() if x.isdigit())},
        "puertos": puertos, "macs": macs, "vecinos": vecinos,
    }


def bucle_snmp():
    while True:
        for n in TOPO.get()["nodos"]:
            if n.get("snmp"):
                try:
                    datos = leer_snmp(n, snmp.get(n["id"]))
                except Exception as e:
                    datos = {"error": str(e)[:200], "ts": int(time.time())}
                snmp[n["id"]] = datos
                if not datos.get("error"):
                    guardar_muestra(n["id"], cpu=datos["cpu"], mem=datos["mem"], ping=(pings.get(n["id"]) or {}).get("ms"))
        time.sleep(60)


# ---------- iLO de HPE (Redfish) ----------

SSL_ILO = ssl.create_default_context()
SSL_ILO.check_hostname, SSL_ILO.verify_mode = False, ssl.CERT_NONE   # certificado autofirmado de la iLO
SSL_ILO.set_ciphers("DEFAULT:@SECLEVEL=0")                         # iLO 4 solo habla cifrados viejos


def redfish(ip, ruta, cred):
    auth = base64.b64encode(f"{cred['usuario']}:{cred['clave']}".encode()).decode()
    req = urllib.request.Request(f"https://{ip}{ruta}", headers={"Authorization": "Basic " + auth})
    with urllib.request.urlopen(req, context=SSL_ILO, timeout=30) as r:
        return json.load(r)


def leer_ilo(nodo):
    ip = nodo["ilo"]
    cred = ILO_CRED.get().get(ip)
    if not cred:
        return {"error": f"sin credenciales para {ip} en ilo.json", "ts": int(time.time())}
    sis = redfish(ip, "/redfish/v1/Systems/1/", cred)
    pot = redfish(ip, "/redfish/v1/Chassis/1/Power/", cred)
    ter = redfish(ip, "/redfish/v1/Chassis/1/Thermal/", cred)
    man = redfish(ip, "/redfish/v1/Managers/1/", cred)
    salud = lambda o: (o.get("Status") or {}).get("Health") or "–"
    temps = [{"sensor": t["Name"], "c": t["CurrentReading"], "critico": t.get("UpperThresholdCritical") or None,
              "salud": salud(t)} for t in ter.get("Temperatures", [])
             if (t.get("Status") or {}).get("State") == "Enabled" and t.get("CurrentReading")]
    entrada = next((t["c"] for t in temps if "Inlet" in t["sensor"]), None)
    return {
        "ts": int(time.time()), "modelo": sis.get("Model"), "serie": (sis.get("SerialNumber") or "").strip(),
        "encendido": sis.get("PowerState"), "salud": salud(sis), "bios": sis.get("BiosVersion"),
        "cpu": ((sis.get("ProcessorSummary") or {}).get("Model") or "").strip(), "cpus": (sis.get("ProcessorSummary") or {}).get("Count"),
        "ram_gb": (sis.get("MemorySummary") or {}).get("TotalSystemMemoryGiB"),
        "firmware": man.get("FirmwareVersion"),
        "licencia": ((man.get("Oem") or {}).get("Hp") or {}).get("License", {}).get("LicenseString"),
        "watts": pot.get("PowerConsumedWatts"),
        "fuentes": [{"nombre": f"Fuente {i + 1}", "watts": f.get("PowerCapacityWatts"), "salud": salud(f),
                     "estado": (f.get("Status") or {}).get("State")} for i, f in enumerate(pot.get("PowerSupplies", []))],
        "ventiladores": [{"nombre": f["FanName"], "pct": f.get("CurrentReading"), "salud": salud(f)}
                         for f in ter.get("Fans", []) if (f.get("Status") or {}).get("State") == "Enabled"],
        "temps": temps, "entrada": entrada,
    }


def bucle_ilo():
    while True:
        for n in TOPO.get()["nodos"]:
            if n.get("ilo"):
                try:
                    datos = leer_ilo(n)
                except Exception as e:
                    datos = {"error": str(e)[:200], "ts": int(time.time())}
                ilo[n["id"]] = datos
                if not datos.get("error"):
                    guardar_muestra(n["id"], ping=(pings.get(n["id"]) or {}).get("ms"), watts=datos["watts"], temp=datos["entrada"])
        time.sleep(60)


def alertas_ilo(a, il):
    add = lambda nivel, texto: a.append({"nivel": nivel, "texto": texto})
    if il.get("error"):
        return add("aviso", "iLO: " + il["error"])
    if il["salud"] not in ("OK", "–"):
        add("critico" if il["salud"] == "Critical" else "aviso", f"Salud del servidor: {il['salud']}")
    if il["encendido"] != "On":
        add("info", "Servidor apagado (la iLO responde)")
    for f in il["fuentes"]:
        if f["estado"] != "Enabled" or f["salud"] != "OK":
            add("critico", f"{f['nombre']}: {f['salud']} ({f['estado']})")
    for f in il["ventiladores"]:
        if f["salud"] != "OK":
            add("critico", f"{f['nombre']}: {f['salud']}")
    for t in il["temps"]:
        if t["critico"] and t["c"] >= t["critico"] - 5:
            add("critico", f"Temperatura {t['sensor']} {t['c']} °C (límite {t['critico']} °C)")


# ---------- UniFi: clientes del AP (API de integración, clave en datos/unifi.key) ----------
UNIFI_URL = "https://192.168.1.132:11443/proxy/network/integration/v1"
UNIFI_AP = "ap-unifi"   # nodo de la topología del AP
WIFIS = {"wifi-router", UNIFI_AP}   # un equipo colgado de una de estas WiFi se mueve a la que de verdad usa
unifi_clientes = {"macs": set(), "ips": set(), "lista": [], "ts": 0}
REGISTRO = Json("dispositivos.json", {})
FALTAS_DESCONECTADO = 3   # vueltas de 60 s sin verlo para darlo por desconectado (el móvil duerme la WiFi a ratos)
MOVIL = re.compile(r"iphone|ipad|galaxy|android|pixel|redmi|xiaomi|huawei|oppo|honor|oneplus|motorola|moto |phone|tab", re.I)


def nombre_cliente(c):
    """UniFi llama a los equipos "Galaxy-Tab-A11 59:06" (o solo la MAC si no sabe): se quita la coletilla."""
    n = re.sub(r"\s+[0-9a-f]{2}:[0-9a-f]{2}$", "", (c.get("name") or "").strip(), flags=re.I)
    return "" if re.fullmatch(r"([0-9a-f]{2}:){5}[0-9a-f]{2}", n, re.I) else n


def registrar_clientes(cl):
    ahora, reg, eventos = int(time.time()), dict(REGISTRO.get()), []
    vistos = {c["macAddress"].lower(): c for c in cl if c.get("macAddress")}
    for mac, c in vistos.items():
        nombre, ip, d = nombre_cliente(c), c.get("ipAddress"), reg.get(mac)
        if not d:
            d = reg[mac] = {"nombre": nombre, "ip": ip, "primera": ahora, "online": True, "faltas": 0}
            eventos.append((ahora, mac, "nuevo", nombre, ip or ""))
        else:
            d = reg[mac] = dict(d)
            if not d.get("online"):
                eventos.append((ahora, mac, "conectado", d.get("nombre") or nombre, ip or ""))
            if ip and d.get("ip") and ip != d["ip"]:
                eventos.append((ahora, mac, "ip", d.get("nombre") or nombre, f"{d['ip']} → {ip}"))
            d.update(ip=ip or d.get("ip"), online=True, faltas=0)
            if nombre and not d.get("nombre"):
                d["nombre"] = nombre
        d["ultima"] = ahora
    for mac, d in reg.items():
        if mac in vistos or not d.get("online"):
            continue
        d = reg[mac] = dict(d, faltas=d.get("faltas", 0) + 1)
        if d["faltas"] >= FALTAS_DESCONECTADO:
            d["online"] = False
            eventos.append((ahora, mac, "desconectado", d.get("nombre") or "", d.get("ip") or ""))
    REGISTRO.guardar(reg)
    if eventos:
        with db() as c:
            c.executemany("INSERT INTO red_evento VALUES (?,?,?,?,?)", eventos)


def red():
    """Vista Red: todo lo que se ha conectado al AP UniFi y su historial."""
    reg = REGISTRO.get()
    with db() as c:
        ev = c.execute("SELECT ts, mac, tipo, nombre, detalle FROM red_evento ORDER BY ts DESC LIMIT 300").fetchall()
    return {"dispositivos": [dict(d, mac=m) for m, d in reg.items()], "ts": unifi_clientes["ts"],
            "eventos": [{"ts": t, "mac": m, "tipo": k, "nombre": n, "detalle": x} for t, m, k, n, x in ev]}


def bucle_unifi():
    while True:
        try:
            with open(os.path.join(DATOS, "unifi.key")) as f:
                clave = f.read().strip()
            def get(ruta):
                req = urllib.request.Request(UNIFI_URL + ruta, headers={"X-API-KEY": clave, "Accept": "application/json"})
                with urllib.request.urlopen(req, context=SSL_SIN_VERIFICAR, timeout=10) as r:
                    return json.load(r)
            site = get("/sites")["data"][0]["id"]
            cl = get(f"/sites/{site}/clients?limit=200")["data"]
            unifi_clientes.update(macs={c["macAddress"].lower() for c in cl if c.get("macAddress")},
                                  ips={c["ipAddress"] for c in cl if c.get("ipAddress")}, lista=cl, ts=time.time())
            registrar_clientes(cl)
        except FileNotFoundError:
            pass
        except Exception as ex:
            print("unifi:", ex, flush=True)
        time.sleep(60)


# ---------- estado agregado y alertas ----------

# ---------- Scrutiny (SMART de discos) ----------
# El nodo de la topología lleva "scrutiny": true (host_id = id del nodo) o "scrutiny": "<host_id>".

SCRUTINY_VIEJO_S = 3 * 3600        # el recolector del host corre cada hora
SMART_TEMP_AVISO, SMART_TEMP_CRITICO = 60, 70
SMART_ESTADO = {1: "SMART indica fallo", 2: "Scrutiny lo marca como fallando", 3: "SMART y Scrutiny indican fallo"}


def iso_a_ts(texto):
    try:
        return int(datetime.fromisoformat(texto.replace("Z", "+00:00")).timestamp())
    except (AttributeError, ValueError):
        return None


def resumir_scrutiny(datos):
    """/api/summary de Scrutiny -> {host_id: [discos]} con solo lo que pinta el panel."""
    hosts = {}
    for v in ((datos.get("data") or {}).get("summary") or {}).values():
        d, s = v.get("device") or {}, v.get("smart") or {}
        if d.get("archived"):
            continue
        temps = [t["temp"] for t in v.get("temp_history") or [] if t.get("temp")]
        hosts.setdefault(d.get("host_id") or "", []).append({
            "nombre": d.get("device_name") or "", "tipo": d.get("device_type") or "",
            "modelo": d.get("model_name") or "", "serie": d.get("serial_number") or "",
            "capacidad": d.get("capacity") or 0, "estado": d.get("device_status") or 0,
            "temp": s.get("temp"), "horas": s.get("power_on_hours"), "lectura": iso_a_ts(s.get("collector_date")),
            "temp_min": min(temps) if temps else None, "temp_max": max(temps) if temps else None,
        })
    for discos in hosts.values():
        discos.sort(key=lambda x: (x["nombre"], x["tipo"]))
    return hosts


def bucle_scrutiny():
    global scrutiny
    while True:
        if any(n.get("scrutiny") for n in TOPO.get()["nodos"]):
            try:
                with urllib.request.urlopen(SCRUTINY_URL + "/api/summary", timeout=15) as r:
                    scrutiny = {"ts": int(time.time()), "hosts": resumir_scrutiny(json.load(r))}
            except Exception as e:
                scrutiny = {"ts": int(time.time()), "error": str(e)[:200]}
        time.sleep(300)


def scrutiny_de(nodo):
    """Discos SMART de un nodo para estado(); None si el nodo no usa Scrutiny o aún no hay lectura."""
    if not nodo.get("scrutiny") or not scrutiny:
        return None
    if scrutiny.get("error"):
        return {"ts": scrutiny["ts"], "error": scrutiny["error"]}
    host = nodo["scrutiny"] if isinstance(nodo["scrutiny"], str) else nodo["id"]
    return {"ts": scrutiny["ts"], "discos": scrutiny["hosts"].get(host, [])}


def alertas_scrutiny(a, sc, ahora):
    add = lambda nivel, texto: a.append({"nivel": nivel, "texto": texto})
    if sc.get("error"):
        return add("aviso", "Scrutiny: " + sc["error"])
    if not sc["discos"]:
        return add("aviso", "Scrutiny: sin discos para este equipo")
    for d in sc["discos"]:
        nombre = f"Disco {d['tipo'] or d['nombre']}" + (f" ({d['modelo']})" if d["modelo"] else "")
        if d["estado"]:
            add("critico", f"{nombre}: {SMART_ESTADO.get(d['estado'], 'fallo')}")
        elif d["temp"] and d["temp"] >= SMART_TEMP_AVISO:
            add("critico" if d["temp"] >= SMART_TEMP_CRITICO else "aviso", f"{nombre} a {d['temp']} °C")
    ultima = max((d["lectura"] or 0) for d in sc["discos"])
    if ahora - ultima > SCRUTINY_VIEJO_S:
        add("aviso", f"Scrutiny: sin lecturas SMART desde hace {(ahora - ultima) // 3600:.0f} h")


def alertas_de(nodo, rep, ping, sn):
    a = []
    add = lambda nivel, texto: a.append({"nivel": nivel, "texto": texto})
    if nodo.get("agente"):
        if not rep:
            add("aviso", "Agente sin instalar")
        elif time.time() - rep["recibido"] > OFFLINE_S:
            add("critico", "Sin datos del agente (caído o apagado)")
    elif nodo.get("ip") and ping and not ping["ok"] and not nodo.get("apagable"):
        # IoT y desconocidos pueden dormirse o irse: solo aviso
        add("aviso" if nodo["tipo"] in ("iot", "desconocido") else "critico", "No responde a ping")
    if nodo.get("snmp") and sn and sn.get("error"):
        add("aviso", "SNMP: " + sn["error"])
    if nodo.get("ilo") and ilo.get(nodo["id"]):
        alertas_ilo(a, ilo[nodo["id"]])
    if not rep or time.time() - rep["recibido"] > OFFLINE_S:
        return a
    sc = scrutiny_de(nodo)   # solo con el equipo encendido: apagado, Scrutiny tampoco lee
    if sc:
        alertas_scrutiny(a, sc, time.time())
    if rep["cpu"] > 90:
        add("aviso", f"CPU al {rep['cpu']:.0f}%")
    m = rep["memoria"]
    if m["total"] > 0 and m["usada"] / m["total"] > 0.9:
        add("aviso", f"RAM al {100 * m['usada'] / m['total']:.0f}%")
    for d in rep["discos"]:
        if d["total"] <= 0:
            continue
        uso = 100 * d["usado"] / d["total"]
        if uso > 85:
            add("critico" if uso > 95 else "aviso", f"Disco {d['punto']} al {uso:.0f}%")
    ignorar = set(nodo.get("ignorar_servicios", []))
    caidos = [s["unidad"] for s in rep["servicios"] if s["activo"] == "failed" and s["unidad"] not in ignorar]
    if caidos:
        add("critico", "Servicios caídos: " + ", ".join(caidos))
    for c in rep.get("docker") or []:
        if c["estado"] in ("restarting", "dead") or (c["estado"] == "exited" and "Exited (0)" not in c["detalle"]):
            add("aviso", f"Contenedor {c['nombre']}: {c['detalle']}")
        if "unhealthy" in c["detalle"]:
            add("info", f"Contenedor {c['nombre']} unhealthy")
    act = rep["actualizaciones"]
    if act.get("seguridad"):
        add("aviso", f"{act['seguridad']} actualizaciones de seguridad")
    if act.get("pendientes"):
        add("info", f"{act['pendientes']} actualizaciones pendientes")
    if act.get("reinicio"):
        add("info", "Reinicio pendiente")
    for t in rep["temperaturas"]:
        if t["c"] > 85:
            add("aviso", f"Temperatura {t['sensor']} {t['c']:.0f} °C")
    for vm in (rep.get("proxmox") or {}).get("vms", []):
        if vm["arranque"] and vm["estado"] != "running":
            add("critico", f"VM {vm['vmid']} {vm['nombre']} parada")
        elif vm["cpu"] > 90:
            add("aviso", f"VM {vm['vmid']} {vm['nombre']} al {vm['cpu']:.0f}% de CPU")
    return a


# ---------- servicios web (vista Servicios) ----------
serv_estado = {}        # id servicio -> {"ok": bool, "codigo": int|None, "ms": float|None, "error": str, "ts": int}
SSL_SIN_VERIFICAR = ssl._create_unverified_context()


class SinRedireccion(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


ABRIR_SIN_REDIR = urllib.request.build_opener(SinRedireccion, urllib.request.HTTPSHandler(context=SSL_SIN_VERIFICAR))


def comprobar_servicio(s):
    """Cualquier respuesta HTTP (también 3xx/401/403) = el servicio contesta; 5xx = contesta pero falla."""
    url = s.get("comprobar") or s.get("url")
    if not url:
        return None   # servicio local informativo, sin endpoint accesible desde el panel
    t0 = time.time()
    try:
        r = ABRIR_SIN_REDIR.open(urllib.request.Request(url, method="GET"), timeout=6)
        codigo = r.status
    except urllib.error.HTTPError as e:
        codigo = e.code
    except Exception as e:
        return {"ok": False, "codigo": None, "ms": None, "error": str(getattr(e, "reason", e))[:80], "ts": int(time.time())}
    return {"ok": codigo < 500, "codigo": codigo, "ms": round((time.time() - t0) * 1000), "error": "", "ts": int(time.time())}


def bucle_servicios():
    with ThreadPoolExecutor(8) as ex:
        while True:
            lista = [s for g in SERVICIOS.get().get("grupos", []) for s in g.get("servicios", [])]
            filas = []
            # si el equipo que lo aloja se apaga a propósito (apagable), el rato apagado no cuenta para la disponibilidad
            apagables = {n["id"] for n in TOPO.get()["nodos"] if n.get("apagable")}
            for s, r in zip(lista, ex.map(comprobar_servicio, lista)):
                if r is None:
                    serv_estado.pop(s["id"], None)
                    continue
                serv_estado[s["id"]] = r
                if not r["ok"] and s.get("host") in apagables and not (pings.get(s["host"]) or {}).get("ok"):
                    continue
                filas.append((r["ts"], s["id"], int(r["ok"]), r["ms"]))
            with db() as c:
                c.executemany("INSERT INTO servicio (ts, id, ok, ms) VALUES (?,?,?,?)", filas)
            time.sleep(60)


def bucle_resumen():
    """Cada minuto guarda cuántos equipos están en línea, alertas y servicios en marcha."""
    time.sleep(90)   # que ping y servicios tengan datos
    while True:
        try:
            e = estado()
            equipos = [n for n in e["nodos"] if n["tipo"] not in VIRTUALES]
            svs = [s for g in e["servicios"] for s in g["servicios"] if s.get("estado")]
            with db() as c:
                c.execute("INSERT INTO resumen VALUES (?,?,?,?,?,?,?)", (int(time.time()), sum(n["online"] for n in equipos), len(equipos),
                          e["resumen"]["critico"], e["resumen"]["aviso"], sum(s["estado"]["ok"] for s in svs), len(svs)))
        except Exception as ex:
            print("resumen:", ex, flush=True)
        time.sleep(60)


def historia_servicios():
    """Uptime de 24 h y 7 días por servicio y los últimos cambios de estado (caídas y vueltas)."""
    ahora = int(time.time())
    with db() as c:
        filas = c.execute("SELECT id, ts, ok FROM servicio WHERE ts >= ? ORDER BY id, ts", (ahora - 7 * 86400,)).fetchall()
    uptime, eventos, previo = {}, [], {}
    for sid, ts, ok in filas:
        u = uptime.setdefault(sid, {"h24": [0, 0], "d7": [0, 0]})
        u["d7"][0] += ok; u["d7"][1] += 1
        if ts >= ahora - 86400:
            u["h24"][0] += ok; u["h24"][1] += 1
        if sid in previo and previo[sid] != ok:
            eventos.append({"ts": ts, "id": sid, "ok": bool(ok)})
        previo[sid] = ok
    pct = lambda a: round(100 * a[0] / a[1], 2) if a[1] else None
    return {"uptime": {k: {"h24": pct(v["h24"]), "d7": pct(v["d7"]), "desde": None} for k, v in uptime.items()},
            "eventos": sorted(eventos, key=lambda x: -x["ts"])[:25]}


def velocidad_puerto(sn, nombre):
    """Mbps negociados (ifHighSpeed) de un puerto del switch, o 0 si no se sabe o el puerto está caído."""
    for pt in (sn or {}).get("puertos", []):
        if pt["nombre"] == nombre and pt.get("up"):
            return pt.get("velocidad", 0)
    return 0


def estado():
    topo = TOPO.get()
    nodos = [dict(n) for n in topo["nodos"]]
    ids = {n["id"] for n in nodos}
    enlaces = [dict(e) for e in topo.get("enlaces", [])]
    with lock:
        reps = dict(reportes)
    # agentes que reportan pero no están en la topología: se añaden solos
    for nombre in reps:
        if nombre not in ids:
            nodos.append({"id": nombre, "nombre": nombre, "tipo": "servidor", "agente": True, "auto": True})
            ids.add(nombre)
    # VMs: se cuelgan de su hipervisor por MAC; las VMs sin agente aparecen igualmente
    mac_a_nodo = {}
    for nombre, r in reps.items():
        for i in r.get("red", []):
            if i.get("mac"):
                mac_a_nodo[i["mac"].lower()] = nombre
    normal = lambda s: re.sub(r"[^a-z0-9]", "", (s or "").lower())
    por_nombre = {normal(n["id"]): n["id"] for n in nodos}
    por_nombre.update({normal(n["nombre"]): n["id"] for n in nodos})
    # WiFi: lo que el AP UniFi tiene conectado cuelga de él; lo demás, de la WiFi del router (datos de hace < 5 min)
    if UNIFI_AP in ids and time.time() - unifi_clientes["ts"] < 300:
        macs_agente = {}
        for m, nombre in mac_a_nodo.items():
            macs_agente.setdefault(nombre, set()).add(m)
        for n in nodos:
            if n.get("padre") not in WIFIS:
                continue
            macs = {(n.get("mac") or "").lower()} | macs_agente.get(n["id"], set())
            en_ap = bool(macs & unifi_clientes["macs"]) or (n.get("ip") in unifi_clientes["ips"] and not n.get("mac"))
            n["padre"], n["punteado"] = (UNIFI_AP if en_ap else "wifi-router"), True
            if en_ap:
                n["enlace"], n["_en_ap"] = "WiFi UniFi", True
            elif n.get("enlace") == "WiFi UniFi":
                n.pop("enlace")
        # lo que va detrás del extensor (MAC-NAT: el AP ve su IP con la MAC del extensor) también cuenta como conectado
        for n in nodos:
            if n.get("ip") in unifi_clientes["ips"]:
                n["_en_ap"] = True
        # lo que está conectado al AP y no es ningún equipo conocido (móviles, visitas…): aparece solo mientras esté
        conocidas = {(n.get("mac") or "").lower() for n in nodos} | set(mac_a_nodo)
        ips = {n.get("ip") for n in nodos if n.get("ip")}
        reg = REGISTRO.get()
        for c in unifi_clientes["lista"]:
            mac, ip = (c.get("macAddress") or "").lower(), c.get("ipAddress")
            if not mac or mac in conocidas or ip in ips:
                continue
            nombre = (reg.get(mac) or {}).get("nombre") or nombre_cliente(c) or "Desconocido"
            nodos.append({"id": "wifi-" + mac.replace(":", ""), "nombre": nombre, "tipo": "movil" if MOVIL.search(nombre) else "desconocido",
                          "ip": ip, "mac": mac, "padre": UNIFI_AP, "enlace": "WiFi UniFi", "punteado": True, "auto": True, "_en_ap": True,
                          "so": "visto por el AP UniFi (no está en la topología)"})
            ids.add(nodos[-1]["id"])
    for nombre, r in reps.items():
        for vm in (r.get("proxmox") or {}).get("vms", []):
            hijo = next((mac_a_nodo[m] for m in vm["macs"] if m in mac_a_nodo), None) or por_nombre.get(normal(vm["nombre"]))
            if hijo is None:
                hijo = f"{nombre}/vm{vm['vmid']}"
                if hijo not in ids:
                    nodos.append({"id": hijo, "nombre": vm["nombre"], "tipo": "lxc" if vm.get("tipo") == "lxc" else "vm", "auto": True, "sin_agente": True, "vm": vm})
                    ids.add(hijo)
            for n in nodos:
                if n["id"] == hijo:
                    if not n.get("padre") or n.get("auto_padre"):
                        n["padre"], n["auto_padre"] = nombre, True
                    n.setdefault("enlace", f"VM {vm['vmid']}")
                    n["vm"] = vm
    # puertos del switch por MAC (en ambos sentidos: hijos del switch y su propio padre)
    def macs_de(n):
        m = [i.get("mac", "").lower() for i in (reps.get(n["id"]) or {}).get("red", [])]
        return m + ([n["mac"].lower()] if n.get("mac") else [])
    por_id = {n["id"]: n for n in nodos}
    for sid, sn in snmp.items():
        tabla = sn.get("macs", {})
        for n in nodos:
            if n.get("padre") == sid:
                p = next((tabla[m] for m in macs_de(n) if m in tabla), None)
                if p:
                    n["enlace"] = f'{n["cable"]} · {p}' if n.get("cable") else p   # "cable": qué boca del equipo (iLO, eth0…)
                    n["enlace_vel"] = velocidad_puerto(sn, p)
            elif n["id"] == sid and n.get("padre") in por_id:
                p = next((tabla[m] for m in macs_de(por_id[n["padre"]]) if m in tabla), None)
                if p:
                    n["enlace"] = p
                    n["enlace_vel"] = velocidad_puerto(sn, p)
    resumen = {"total": 0, "ok": 0, "critico": 0, "aviso": 0, "info": 0}
    ahora = time.time()
    for n in nodos:
        rep = reps.get(n["id"])
        n["reporte"] = rep
        if rep and "gpus" in rep:
            n["gpus"] = rep["gpus"]
        p = pings.get(n["id"])
        n["ping"] = p if p and ahora - p["ts"] <= 120 else None   # un ping viejo (nodo quitado de la topología) no cuenta
        if n.pop("_en_ap", False) and not (n["ping"] and n["ping"]["ok"]):   # conectado al AP aunque no conteste al ping (móviles)
            n["ping"] = {"ok": True, "ms": None, "ts": ahora, "unifi": True}
        n["snmp"] = {k: v for k, v in snmp.get(n["id"], {}).items() if k != "macs"} if n.get("snmp") else None
        n["ilo_datos"] = ilo.get(n["id"]) if n.get("ilo") else None
        n["smart"] = scrutiny_de(n)
        n["alertas"] = alertas_de(n, rep, n["ping"], snmp.get(n["id"]))
        niveles = {x["nivel"] for x in n["alertas"]}
        n["salud"] = "critico" if "critico" in niveles else "aviso" if "aviso" in niveles else "ok"
        if n.get("sin_agente"):
            n["salud"] = "ok" if n["vm"]["estado"] == "running" else "apagado"
        elif n.get("apagable") and n["ping"] and not n["ping"]["ok"]:
            n["salud"] = "apagado"
        n["online"] = bool(rep and ahora - rep["recibido"] <= OFFLINE_S) or bool(n["ping"] and n["ping"]["ok"]) \
            or bool(n.get("sin_agente") and n["vm"]["estado"] == "running")
        if n["tipo"] not in VIRTUALES:
            resumen["total"] += 1
            resumen["ok"] += n["salud"] in ("ok", "apagado")
        for x in n["alertas"]:
            resumen[x["nivel"]] += 1
    salud_nodo = {n["id"]: n["salud"] for n in nodos}
    servicios = [{"nombre": g["nombre"], "servicios": [dict(s, estado=serv_estado.get(s["id"]), salud_host=salud_nodo.get(s.get("host")))
                                                       for s in g.get("servicios", [])]}
                 for g in SERVICIOS.get().get("grupos", [])]
    return {"ts": int(ahora), "nodos": nodos, "enlaces": enlaces, "redes": REDES.get(), "resumen": resumen, "servicios": servicios, "wazuh": WAZUH.get(), "expuesto": EXPUESTO.get()}


# ---------- sesión ----------

def firmar(exp):
    return f"{exp}.{hmac.new(CONFIG.get()['secreto'].encode(), str(exp).encode(), hashlib.sha256).hexdigest()}"


def sesion_valida(cookie):
    m = re.search(r"infra_sesion=(\d+)\.([0-9a-f]+)", cookie or "")
    return bool(m and int(m.group(1)) > time.time() and hmac.compare_digest(firmar(int(m.group(1))), f"{m.group(1)}.{m.group(2)}"))


def clave_ok(clave):
    c = CONFIG.get()
    h = hashlib.scrypt(clave.encode(), salt=bytes.fromhex(c["sal"]), n=2**14, r=8, p=1).hex()
    return hmac.compare_digest(h, c["clave"])


def validar_gpus(rep):
    """Valida la extensión opcional sin admitir booleanos, NaN ni coerciones."""
    if "gpus" not in rep:
        return
    gpus = rep["gpus"]
    if not isinstance(gpus, list) or len(gpus) > 32:
        raise ValueError("gpus debe ser una lista de hasta 32 GPUs")
    limites = {"util": (0, 100), "vram_usada": (0, 16_777_216),
               "vram_total": (1, 16_777_216), "temp": (-50, 200),
               "watts": (0, 100_000), "limite_w": (0, 100_000)}
    for gpu in gpus:
        if not isinstance(gpu, dict) or not isinstance(gpu.get("nombre"), str) or not 1 <= len(gpu["nombre"].strip()) <= 256:
            raise ValueError("nombre de GPU inválido")
        for campo, (minimo, maximo) in limites.items():
            v = gpu.get(campo)
            if type(v) not in (int, float) or not minimo <= v <= maximo or not math.isfinite(v):
                raise ValueError("métrica GPU inválida: " + campo)
        if gpu["vram_usada"] > gpu["vram_total"]:
            raise ValueError("VRAM usada superior al total")


TIPOS = {".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png"}


class H(BaseHTTPRequestHandler):
    server_version = "infra"

    def log_message(self, *a):
        pass

    def responder(self, codigo, cuerpo, tipo="application/json", extra=None):
        datos = cuerpo if isinstance(cuerpo, bytes) else json.dumps(cuerpo, ensure_ascii=False).encode()
        self.send_response(codigo)
        self.send_header("Content-Type", tipo)
        self.send_header("Content-Length", str(len(datos)))
        self.send_header("Cache-Control", "no-store")
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(datos)

    def cuerpo(self):
        n = int(self.headers.get("Content-Length", 0))
        if n > 5_000_000:
            raise ValueError("demasiado grande")
        return json.loads(self.rfile.read(n) or b"{}")

    def do_POST(self):
        ruta = urlparse(self.path).path
        if ruta == "/api/reporte":
            token = (self.headers.get("Authorization") or "").removeprefix("Bearer ").strip()
            nombre = next((n for n, t in AGENTES.get().items() if token and hmac.compare_digest(t, token)), None)
            if not nombre:
                return self.responder(401, {"error": "token"})
            try:
                rep = self.cuerpo()
                if not isinstance(rep, dict):
                    raise ValueError("reporte inválido")
                validar_gpus(rep)
            except (ValueError, TypeError):
                return self.responder(400, {"error": "reporte GPU inválido"})
            rep["nombre"], rep["recibido"] = nombre, time.time()
            rep["ip_origen"] = self.client_address[0]
            with lock:
                reportes[nombre] = rep
            m, discos = rep["memoria"], rep["discos"]
            raiz = next((d for d in discos if d["punto"] == "/"), discos[0] if discos else None)
            gpu = (rep.get("gpus") or [None])[0]
            guardar_muestra(nombre, cpu=rep["cpu"], mem=100 * m["usada"] / m["total"],
                            disco=100 * raiz["usado"] / raiz["total"] if raiz else None,
                            rx=sum(i["rx"] for i in rep["red"]), tx=sum(i["tx"] for i in rep["red"]),
                            ping=(pings.get(nombre) or {}).get("ms"),
                            gpu=gpu["util"] if gpu else None,
                            vram=100 * gpu["vram_usada"] / gpu["vram_total"] if gpu else None,
                            gpu_temp=gpu["temp"] if gpu else None, gpu_w=gpu["watts"] if gpu else None)
            return self.responder(200, {"ok": True})
        if ruta == "/api/wazuh":
            # resumen de alertas que calcula el propio contenedor wazuh (su agente firma con su token)
            token = (self.headers.get("Authorization") or "").removeprefix("Bearer ").strip()
            if not (token and hmac.compare_digest(AGENTES.get().get("wazuh", ""), token)):
                return self.responder(401, {"error": "token"})
            datos = self.cuerpo()
            datos["recibido"] = int(time.time())
            WAZUH.guardar(datos)
            return self.responder(200, {"ok": True})
        if ruta == "/api/login":
            time.sleep(0.5)
            if clave_ok(self.cuerpo().get("clave", "")):
                exp = int(time.time() + SESION_H * 3600)
                return self.responder(200, {"ok": True}, extra={
                    "Set-Cookie": f"infra_sesion={firmar(exp)}; Max-Age={SESION_H * 3600}; Path=/; HttpOnly; SameSite=Strict"})
            return self.responder(403, {"error": "clave incorrecta"})
        if ruta == "/api/logout":
            return self.responder(200, {"ok": True}, extra={"Set-Cookie": "infra_sesion=; Max-Age=0; Path=/"})
        self.responder(404, {"error": "no existe"})

    def secreto_seguridad(self):
        """Secreto compartido con la app de seguridad (fichero seguridad-secreto en el directorio de datos)."""
        try:
            with open(os.path.join(DATOS, "seguridad-secreto"), encoding="utf-8") as f:
                return f.read().strip()
        except OSError:
            return ""

    def proxy_seguridad(self, u):
        """Reenvía /seguridad/* a la app Next.js del LXC de Wazuh, solo con sesión válida del panel.

        Solo GET. Pasa el flujo por trozos para que el canal en directo (SSE) no se retenga.
        """
        if not sesion_valida(self.headers.get("Cookie")):
            return self.responder(401, {"error": "sesion"})
        destino = urlparse(SEGURIDAD_URL)
        ruta = u.path + ("?" + u.query if u.query else "")
        try:
            # 20 s cubre de sobra el latido de 8 s del canal en directo
            con = http.client.HTTPConnection(destino.hostname, destino.port or 80, timeout=20)
            cab = {"Accept": self.headers.get("Accept", "*/*"), "Accept-Encoding": "identity"}
            secreto = self.secreto_seguridad()
            if secreto:
                cab["X-Panel-Secreto"] = secreto
            con.request("GET", ruta, headers=cab)
            r = con.getresponse()
        except (OSError, http.client.HTTPException):
            return self.responder(502, b"El panel de seguridad no responde", "text/plain; charset=utf-8")
        try:
            self.send_response(r.status)
            for k, v in r.getheaders():
                if k.lower() in PASA_DE_SEGURIDAD:
                    if k.lower() == "cache-control":
                        v = v.replace("public", "private")
                    elif k.lower() == "location":
                        v = v.removeprefix(SEGURIDAD_URL)  # que la redirección vuelva a pasar por el panel
                    self.send_header(k, v)
            # solo este panel puede incrustarlo
            self.send_header("Content-Security-Policy", "frame-ancestors 'self'")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Connection", "close")
            self.end_headers()
            while True:
                trozo = r.read1(8192)
                if not trozo:
                    break
                self.wfile.write(trozo)
        except (OSError, http.client.HTTPException):
            pass  # el navegador cerró la pestaña o el origen cortó
        finally:
            con.close()

    def do_GET(self):
        u = urlparse(self.path)
        if u.path == "/seguridad" or u.path.startswith("/seguridad/"):
            return self.proxy_seguridad(u)
        if u.path == "/api/versiones":
            # solo para el radar de versiones (LXC agentes): imágenes Docker, Proxmox y apt pendientes
            token = (self.headers.get("Authorization") or "").removeprefix("Bearer ").strip()
            if not (token and hmac.compare_digest(AGENTES.get().get("agentes", ""), token)):
                return self.responder(401, {"error": "token"})
            with lock:
                datos = {n: {"so": r.get("so"), "recibido": int(r.get("recibido", 0)),
                             "docker": [d["imagen"] for d in (r.get("docker") or [])],
                             "proxmox": (r.get("proxmox") or {}).get("version"),
                             "actualizaciones": r.get("actualizaciones")} for n, r in reportes.items()}
            return self.responder(200, datos)
        if u.path.startswith("/api/"):
            if not sesion_valida(self.headers.get("Cookie")):
                return self.responder(401, {"error": "sesion"})
            if u.path == "/api/estado":
                return self.responder(200, estado())
            if u.path == "/api/red":
                return self.responder(200, red())
            if u.path == "/api/servicios_historia":
                return self.responder(200, historia_servicios())
            if u.path == "/api/panorama":
                q = parse_qs(u.query)
                return self.responder(200, panorama(min(float(q.get("horas", ["24"])[0]), 24 * RETENCION_DIAS)))
            if u.path == "/api/historia":
                q = parse_qs(u.query)
                return self.responder(200, historia(q["host"][0], min(float(q.get("horas", ["24"])[0]), 24 * RETENCION_DIAS)))
            return self.responder(404, {"error": "no existe"})
        nombre = "index.html" if u.path in ("/", "") else os.path.basename(u.path)
        ruta = os.path.join(WEB, nombre)
        if not os.path.isfile(ruta):
            return self.responder(404, b"no existe", "text/plain")
        with open(ruta, "rb") as f:
            self.responder(200, f.read(), TIPOS.get(os.path.splitext(nombre)[1], "application/octet-stream"))


def inicializar():
    os.makedirs(DATOS, exist_ok=True)
    if not os.path.exists(CONFIG.ruta):
        clave = os.environ.get("CLAVE_INICIAL") or secrets.token_urlsafe(12)
        sal = secrets.token_bytes(16)
        CONFIG.guardar({"secreto": secrets.token_hex(32), "sal": sal.hex(),
                        "clave": hashlib.scrypt(clave.encode(), salt=sal, n=2**14, r=8, p=1).hex()})
        print("clave inicial del panel:", clave, flush=True)
    if not os.path.exists(AGENTES.ruta):
        AGENTES.guardar({})


def vigilado(f):
    """Un bucle que falla (BD bloqueada, un dato raro…) se vuelve a arrancar en vez de morirse en silencio."""
    def correr():
        while True:
            try:
                f()
            except Exception as ex:
                print(f"{f.__name__} falló, se reinicia en 10 s: {ex!r}", flush=True)
            time.sleep(10)
    return correr


if __name__ == "__main__":
    inicializar()
    for f in (persistir_reportes, bucle_ping, bucle_snmp, bucle_ilo, bucle_scrutiny, bucle_unifi, bucle_servicios, bucle_resumen, limpiar_historia):
        threading.Thread(target=vigilado(f), daemon=True).start()
    print(f"panel en :{PUERTO}", flush=True)
    ThreadingHTTPServer(("0.0.0.0", PUERTO), H).serve_forever()
