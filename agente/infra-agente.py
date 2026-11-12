#!/usr/bin/env python3
"""Agente del panel de infraestructura.

Recoge el estado del equipo cada INTERVALO segundos y lo envía (push) al panel.
No abre puertos. Solo usa la biblioteca estándar de Python.
Config: /etc/infra-agente.conf  (PANEL=http://192.168.1.172:8095  TOKEN=...  NOMBRE=...)
"""
import csv
import glob
import math
import http.client
import ipaddress
import json
import os
import platform
from pathlib import Path
import re
import shutil
import socket
import subprocess
import threading
import time
import urllib.request

VERSION = "1.0"
CONF = "/etc/infra-agente.conf"
INTERVALO = 30
FS_REALES = {"ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "vfat", "exfat", "ntfs", "ntfs3", "f2fs", "fuseblk"}
IFACES_IGNORADAS = re.compile(r"^(lo|veth|tap|fwbr|fwpr|fwln|docker|br-|virbr|vnet|wg)")


def leer_conf():
    c = {}
    for linea in open(CONF):
        if "=" in linea and not linea.lstrip().startswith("#"):
            k, v = linea.split("=", 1)
            c[k.strip()] = v.strip()
    return c


def cmd(args, timeout=60):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=timeout).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def leer(ruta, defecto=""):
    try:
        with open(ruta) as f:
            return f.read().strip()
    except OSError:
        return defecto


# ---------- sistema ----------

class Cpu:
    def __init__(self):
        self.prev = self._leer()

    @staticmethod
    def _leer():
        campos = [int(x) for x in open("/proc/stat").readline().split()[1:]]
        inactivo = campos[3] + campos[4]  # idle + iowait
        return sum(campos[:8]), inactivo, campos[4]

    def uso(self):
        total, inactivo, iowait = self._leer()
        dt, di, dio = total - self.prev[0], inactivo - self.prev[1], iowait - self.prev[2]
        self.prev = (total, inactivo, iowait)
        if dt <= 0:
            return 0.0, 0.0
        return round(100 * (dt - di) / dt, 1), round(100 * dio / dt, 1)


class Red:
    def __init__(self):
        self.prev, self.t = self._leer(), time.time()

    @staticmethod
    def _leer():
        datos = {}
        for linea in open("/proc/net/dev").readlines()[2:]:
            nombre, resto = linea.split(":", 1)
            nombre = nombre.strip()
            if IFACES_IGNORADAS.match(nombre):
                continue
            v = resto.split()
            datos[nombre] = (int(v[0]), int(v[8]))
        return datos

    def tasas(self):
        ahora, t = self._leer(), time.time()
        dt = max(t - self.t, 1)
        res = []
        for nombre, (rx, tx) in ahora.items():
            prx, ptx = self.prev.get(nombre, (rx, tx))
            res.append({
                "nombre": nombre,
                "rx": max(0, int((rx - prx) / dt)), "tx": max(0, int((tx - ptx) / dt)),
                "estado": leer(f"/sys/class/net/{nombre}/operstate", "?"),
                "velocidad": int(leer(f"/sys/class/net/{nombre}/speed", "0") or 0) if leer(f"/sys/class/net/{nombre}/carrier") == "1" else 0,
                "mac": leer(f"/sys/class/net/{nombre}/address"),
            })
        self.prev, self.t = ahora, t
        return res


def memoria():
    m = {}
    for linea in open("/proc/meminfo"):
        k, v = linea.split(":")
        m[k] = int(v.split()[0]) * 1024
    return {"total": m["MemTotal"], "usada": m["MemTotal"] - m["MemAvailable"],
            "swap_total": m.get("SwapTotal", 0), "swap_usada": m.get("SwapTotal", 0) - m.get("SwapFree", 0)}


def discos():
    vistos, res = set(), []
    for linea in open("/proc/mounts"):
        dev, punto, tipo = linea.split()[:3]
        if tipo not in FS_REALES or dev in vistos or punto.startswith(("/snap", "/var/lib/docker", "/boot/efi")):
            continue
        vistos.add(dev)
        try:
            s = os.statvfs(punto)
        except OSError:
            continue
        total = s.f_blocks * s.f_frsize
        if total < 1 << 30:
            continue
        libre = s.f_bavail * s.f_frsize
        res.append({"punto": punto.replace("\\040", " "), "dispositivo": dev, "tipo": tipo,
                    "total": total, "usado": total - libre})
    return res


def temperaturas():
    res = {}
    for hw in sorted(os.listdir("/sys/class/hwmon")) if os.path.isdir("/sys/class/hwmon") else []:
        base = f"/sys/class/hwmon/{hw}"
        nombre = leer(f"{base}/name", hw)
        for f in os.listdir(base):
            if f.startswith("temp") and f.endswith("_input"):
                try:
                    t = int(leer(f"{base}/{f}")) / 1000
                except ValueError:
                    continue
                if 0 < t < 150:
                    res[nombre] = max(res.get(nombre, 0), t)
    return [{"sensor": k, "c": round(v, 1)} for k, v in res.items()]


def gpus_amd():
    """AMD (amdgpu) por sysfs: sin herramientas extra. Un fallo de una tarjeta no afecta a las demás."""
    resultado = []
    for carpeta in sorted(glob.glob("/sys/class/drm/card[0-9]/device")):
        try:
            d = Path(carpeta)
            if (d / "vendor").read_text().strip() != "0x1002" or not (d / "gpu_busy_percent").exists():
                continue
            nombre = "AMD Radeon"
            slot = next((l.split("=", 1)[1] for l in (d / "uevent").read_text().splitlines() if l.startswith("PCI_SLOT_NAME=")), "")
            if slot and shutil.which("lspci"):
                f = next(csv.reader([cmd(["lspci", "-mm", "-s", slot]).strip()], delimiter=" ", quotechar='"'), [])
                nombre = f[3] if len(f) > 3 else nombre
            hw = next(iter(sorted(glob.glob(str(d / "hwmon/hwmon*")))), None)
            leer = lambda ruta, div: float((Path(ruta)).read_text()) / div
            watts = limite = 0.0
            temp = 0.0
            if hw:
                temp = leer(hw + "/temp1_input", 1000)
                for f in ("power1_average", "power1_input"):
                    if os.path.exists(f"{hw}/{f}"):
                        watts = leer(f"{hw}/{f}", 1e6)
                        break
                if os.path.exists(hw + "/power1_cap"):
                    limite = leer(hw + "/power1_cap", 1e6)
            g = dict(nombre=nombre, util=leer(d / "gpu_busy_percent", 1),
                     vram_usada=round(leer(d / "mem_info_vram_used", 1048576), 1),
                     vram_total=round(leer(d / "mem_info_vram_total", 1048576), 1),
                     temp=temp, watts=watts, limite_w=limite)
            if all(math.isfinite(v) for v in g.values() if not isinstance(v, str)):
                resultado.append(g)
        except Exception:
            continue
    return resultado


def gpus():
    """NVIDIA y AMD opcionales: un fallo nunca impide enviar el resto del reporte."""
    amd = gpus_amd()
    nvidia = gpus_nvidia()
    return (nvidia or []) + amd or None


def gpus_nvidia():
    try:
        ejecutable = shutil.which("nvidia-smi")
        if not ejecutable:
            return None
        salida = subprocess.run([
            ejecutable,
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,power.limit",
            "--format=csv,noheader,nounits",
        ], capture_output=True, text=True, timeout=5, check=True).stdout
        resultado = []
        for fila in csv.reader(salida.splitlines(), skipinitialspace=True):
            nombre, *valores = fila
            if len(valores) != 6 or not nombre.strip():
                return None
            numeros = [float(v) for v in valores]
            if not all(math.isfinite(v) for v in numeros):
                return None
            resultado.append(dict(zip(
                ("nombre", "util", "vram_usada", "vram_total", "temp", "watts", "limite_w"),
                [nombre.strip(), *numeros])))
        return resultado or None
    except Exception:
        return None


def servicios():
    res = []
    for linea in cmd(["systemctl", "list-units", "--type=service", "--all", "--no-legend", "--plain", "--no-pager"]).splitlines():
        p = linea.split(None, 4)
        if len(p) < 4 or p[1] != "loaded" or (p[2] == "inactive" and p[3] == "dead"):
            continue
        res.append({"unidad": p[0].removesuffix(".service"), "activo": p[2], "estado": p[3],
                    "descripcion": p[4] if len(p) > 4 else ""})
    return res


class UnixHTTP(http.client.HTTPConnection):
    def __init__(self, ruta):
        super().__init__("localhost", timeout=10)
        self.ruta = ruta

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(self.ruta)


def docker():
    if not os.path.exists("/var/run/docker.sock"):
        return None
    try:
        c = UnixHTTP("/var/run/docker.sock")
        c.request("GET", "/containers/json?all=1")
        datos = json.loads(c.getresponse().read())
    except (OSError, ValueError):
        return None
    res = []
    for x in datos:
        res.append({"nombre": x["Names"][0].lstrip("/"), "imagen": x["Image"], "estado": x["State"],
                    "detalle": x["Status"], "proyecto": x.get("Labels", {}).get("com.docker.compose.project", ""),
                    "puertos": sorted({f'{p["PublicPort"]}' for p in x.get("Ports", []) if p.get("PublicPort")})})
    return res


PVE = {}


def proxmox():
    if not shutil.which("pvesh"):
        return None
    try:
        recursos = json.loads(cmd(["pvesh", "get", "/cluster/resources", "--output-format", "json"]) or "[]")
    except ValueError:
        return None
    nodo = socket.gethostname()
    vms, almacen = [], []
    for r in recursos:
        if r.get("type") in ("qemu", "lxc") and r.get("node") == nodo:
            conf = cmd(["qm" if r["type"] == "qemu" else "pct", "config", str(r["vmid"])])
            macs = [m.lower() for m in re.findall(r"([0-9A-Fa-f]{2}(?::[0-9A-Fa-f]{2}){5})", conf)]
            vms.append({"vmid": r["vmid"], "nombre": r.get("name"), "tipo": r["type"], "estado": r.get("status"),
                        "cpu": round(100 * r.get("cpu", 0), 1), "vcpus": r.get("maxcpu"),
                        "mem": r.get("mem", 0), "mem_total": r.get("maxmem", 0),
                        "disco_total": r.get("maxdisk", 0), "uptime": r.get("uptime", 0), "macs": macs,
                        "arranque": "onboot: 1" in conf})
        elif r.get("type") == "storage" and r.get("node") == nodo:
            almacen.append({"nombre": r["storage"], "tipo": r.get("plugintype"), "estado": r.get("status"),
                            "total": r.get("maxdisk", 0), "usado": r.get("disk", 0)})
    if "version" not in PVE:
        PVE["version"] = cmd(["pveversion"]).strip()
    return {"vms": vms, "almacenamiento": almacen, "version": PVE["version"]}


# ---------- actualizaciones (lento: se calcula aparte cada 30 min) ----------

ACT = {"pendientes": None, "seguridad": None, "paquetes": [], "reinicio": False, "revisado": 0}


def revisar_actualizaciones():
    while True:
        try:
            if shutil.which("apt-get"):
                salida = cmd(["apt-get", "-s", "-o", "Debug::NoLocking=1", "dist-upgrade"], 300)
                lineas = [l for l in salida.splitlines() if l.startswith("Inst ")]
                ACT["paquetes"] = [l.split()[1] for l in lineas]
                ACT["seguridad"] = sum("security" in l.lower() for l in lineas)
                ACT["reinicio"] = os.path.exists("/var/run/reboot-required")
            elif shutil.which("checkupdates"):
                salida = cmd(["checkupdates"], 300)
                ACT["paquetes"] = [l.split()[0] for l in salida.splitlines() if l.strip()]
                ACT["seguridad"] = None
                ACT["reinicio"] = not os.path.isdir(f"/usr/lib/modules/{platform.release()}")
            ACT["pendientes"] = len(ACT["paquetes"])
            ACT["revisado"] = int(time.time())
        except Exception:
            pass
        time.sleep(1800)


# ---------- descubrimiento de la red (solo si DESCUBRIR=<red> en la conf) ----------

VECINOS = []


def descubrir(red):
    from concurrent.futures import ThreadPoolExecutor
    hosts = [str(ip) for ip in ipaddress.ip_network(red, strict=False).hosts()]
    while True:
        try:
            with ThreadPoolExecutor(64) as ex:
                list(ex.map(lambda ip: cmd(["ping", "-c", "1", "-W", "1", ip], 5), hosts))
            red_obj = ipaddress.ip_network(red, strict=False)
            vistos = []
            for linea in open("/proc/net/arp").readlines()[1:]:
                ip, _, flags, mac = linea.split()[:4]
                if flags != "0x0" and mac != "00:00:00:00:00:00" and ipaddress.ip_address(ip) in red_obj:
                    vistos.append({"ip": ip, "mac": mac.lower()})

            def nombre(v):
                try:
                    v["nombre"] = socket.gethostbyaddr(v["ip"])[0]
                except OSError:
                    v["nombre"] = ""
                return v
            with ThreadPoolExecutor(16) as ex:
                VECINOS[:] = list(ex.map(nombre, vistos))
        except Exception as e:
            print("descubrimiento:", e, flush=True)
        time.sleep(300)


# ---------- estático ----------

def info_fija():
    os_rel = {}
    for linea in leer("/etc/os-release").splitlines():
        if "=" in linea:
            k, v = linea.split("=", 1)
            os_rel[k] = v.strip('"')
    cpu_modelo = next((l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name")), "")
    return {
        "hostname": socket.gethostname(),
        "so": os_rel.get("PRETTY_NAME", platform.system()),
        "kernel": platform.release(),
        "cpu_modelo": cpu_modelo,
        "nucleos": os.cpu_count(),
        "virtual": cmd(["systemd-detect-virt"]).strip() or "none",
        "agente": VERSION,
    }


def ips():
    res = []
    for linea in cmd(["ip", "-4", "-o", "addr"]).splitlines():
        p = linea.split()
        if p[1].startswith("wg") or not IFACES_IGNORADAS.match(p[1]):
            res.append({"iface": p[1], "ip": p[3]})
    return res


def main():
    conf = leer_conf()
    url = conf["PANEL"].rstrip("/") + "/api/reporte"
    fija = info_fija()
    cpu, red = Cpu(), Red()
    threading.Thread(target=revisar_actualizaciones, daemon=True).start()
    if conf.get("DESCUBRIR"):
        threading.Thread(target=descubrir, args=(conf["DESCUBRIR"],), daemon=True).start()
    pve_cache, pve_t = None, 0
    time.sleep(2)
    while True:
        inicio = time.time()
        uso, iowait = cpu.uso()
        if time.time() - pve_t > 60:
            pve_cache, pve_t = proxmox(), time.time()
        carga = os.getloadavg()
        reporte = dict(fija, nombre=conf.get("NOMBRE", fija["hostname"]), ts=int(time.time()),
                       uptime=int(float(leer("/proc/uptime", "0").split()[0])),
                       cpu=uso, iowait=iowait, carga=[round(x, 2) for x in carga],
                       memoria=memoria(), discos=discos(), red=red.tasas(), ips=ips(),
                       temperaturas=temperaturas(), servicios=servicios(), docker=docker(),
                       proxmox=pve_cache, actualizaciones=ACT,
                       vecinos=VECINOS if conf.get("DESCUBRIR") else None)
        gpu = gpus()
        if gpu is not None:
            reporte["gpus"] = gpu
        try:
            req = urllib.request.Request(url, json.dumps(reporte).encode(),
                                         {"Content-Type": "application/json", "Authorization": "Bearer " + conf["TOKEN"]})
            urllib.request.urlopen(req, timeout=15).read()
        except Exception as e:
            print("no se pudo enviar:", e, flush=True)
        time.sleep(max(1, INTERVALO - (time.time() - inicio)))


if __name__ == "__main__":
    main()
