#!/usr/bin/env python3
"""Empresa grande FICTICIA para la demo pública de nd2tech.com («Logística Demo S.A.»).
Genera topologia.json, servicios.json, simulador.json y config.json en la carpeta dada.
Las averías (disco lleno, servicio caído, VM parada, switch sin respuesta, agente sin datos…) son a propósito."""
import json, sys, os

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
L = "127.0.0.1"          # equipos sin agente que «responden»
MUERTO = "192.0.2.254"   # TEST-NET: nunca responde → avería
nodos, equipos = [], {}
mac_n = [0]


def mac():
    mac_n[0] += 1
    return "02:4c:44:%02x:%02x:%02x" % (mac_n[0] >> 16 & 255, mac_n[0] >> 8 & 255, mac_n[0] & 255)


def nodo(id, nombre, tipo, ip, padre, **k):
    n = {"id": id, "nombre": nombre, "tipo": tipo, "ip": ip, "padre": padre}
    n.update(k)
    n.setdefault("ping_ip", L)
    nodos.append(n)
    return n


def red_sin_agente(id, nombre, tipo, ip, padre, vivo=True, **k):
    return nodo(id, nombre, tipo, ip, padre, ping_ip=L if vivo else MUERTO, **k)


def agente(id, perfil):
    equipos[id] = perfil


def linux(so, nucleos, cpu, ram_gb, ram_pct, discos, servicios, virtual="none", kbs=80, **k):
    d = {"so": so, "kernel": "6.8.0-90-generic" if "Ubuntu" in so else "6.12.48-1", "nucleos": nucleos, "virtual": virtual,
         "cpu_modelo": "Intel Xeon Gold 6338" if virtual == "none" else None, "cpu": cpu, "ram_gb": ram_gb, "ram_pct": ram_pct,
         "uptime_dias": 34, "discos": discos, "red": [{"nombre": "eth0", "mac": mac(), "kbs": kbs}], "servicios": servicios,
         "actualizaciones": {"pendientes": 0}}
    d.update(k)
    return d


UB, DEB = "Ubuntu 24.04.3 LTS", "Debian GNU/Linux 13 (trixie)"
nodos.append({"id": "internet", "nombre": "Internet", "tipo": "internet"})
red_sin_agente("fw-1", "Firewall 1 (HA)", "router", "10.10.0.1", "internet", enlace="Fibra 1 Gbps + 4G respaldo", modelo="Firewall perimetral en alta disponibilidad")
red_sin_agente("core-1", "Núcleo 1", "switch", "10.10.0.2", "fw-1", modelo="Switch de núcleo 48× 10G", enlace="2× 10G")
red_sin_agente("core-2", "Núcleo 2", "switch", "10.10.0.3", "core-1", modelo="Switch de núcleo 48× 10G", enlace="Stack")

# ---- CPD: clúster de 3 hipervisores ----
vms_por_host = {
    "pve-01": [("dc-01", "qemu", "Windows Server 2025 · Active Directory", None), ("erp-app", "qemu", UB, "erp"), ("erp-db", "qemu", UB, "sql"),
               ("correo", "qemu", UB, "correo")],
    "pve-02": [("dc-02", "qemu", "Windows Server 2025 · AD secundario", None), ("sga", "qemu", UB, "sga"), ("web-clientes", "lxc", DEB, "web"),
               ("monitor", "lxc", DEB, "monitor"), ("vpn", "lxc", DEB, "vpn")],
    "pve-03": [("ficheros", "lxc", DEB, "ficheros"), ("intranet", "lxc", DEB, "intranet"), ("bi-informes", "qemu", UB, "bi"),
               ("impresion", "lxc", DEB, None), ("rrhh", "qemu", UB, "rrhh")],
}
ip = [20]
for h, (host, vms) in enumerate(vms_por_host.items()):
    nodo(host, host, "hipervisor", f"10.10.1.{11 + h}", "core-1" if h < 2 else "core-2", agente=True,
         so="Proxmox VE 9.1 · clúster cpd", modelo="Servidor 2U · 2× Xeon Gold · 256 GB", enlace="2× 10G LACP")
    lista = []
    for i, (vm, tipo, so, rol) in enumerate(vms):
        ip[0] += 1
        m = mac()
        lista.append({"vmid": 100 * (h + 1) + i, "nombre": vm, "tipo": tipo, "macs": [m], "vcpus": 4, "ram_gb": 16, "ram_pct": 55 + 3 * i,
                      "cpu": 8 + 4 * i, "disco_gb": 200, **({"estado": "stopped"} if vm == "bi-informes" else {})})
        n = nodo(vm, vm, "vm" if tipo == "qemu" else "lxc", f"10.10.2.{ip[0]}", host, mac=m, so=so)
        if rol is None or vm == "bi-informes":
            n["sin_agente"] = True
            if vm == "bi-informes":
                n["ping_ip"] = MUERTO
        else:
            n["agente"] = True
    agente(host, linux(DEB, 64, 22 + 6 * h, 256, 58 + 5 * h, [{"punto": "/", "gb": 100, "uso": 24, "dev": "/dev/mapper/pve-root"}],
                       ["pveproxy", "pvedaemon", "pve-cluster", "corosync", "ceph-mon", "ssh", "chrony"], kbs=900,
                       red=[{"nombre": "bond0", "mac": mac(), "kbs": 900, "vel": 10000}],
                       temp=58 if host == "pve-03" else 40,  # pve-03 se calienta (ventilador)
                       proxmox={"vms": lista, "almacenamiento": [{"nombre": "ceph-vm", "tipo": "rbd", "gb": 24000, "uso": 63},
                                                                   {"nombre": "local", "tipo": "dir", "gb": 100, "uso": 24}]}))

v = lambda **k: linux(UB, 8, k.pop("cpu", 12), k.pop("ram", 16), k.pop("ram_pct", 55), k.pop("discos", [{"punto": "/", "gb": 200, "uso": 45}]),
                      k.pop("servicios", ["ssh"]), virtual="kvm", **k)
agente("erp-app", v(cpu=34, ram=32, ram_pct=71, servicios=["nginx", "erp-app", "erp-colas", "ssh"], actualizaciones={"pendientes": 9, "seguridad": 3}))
agente("erp-db", v(cpu=41, ram=64, ram_pct=86, discos=[{"punto": "/", "gb": 60, "uso": 38}, {"punto": "/var/lib/postgresql", "gb": 1500, "uso": 96.2, "crece_h": 0.01}],
                   servicios=["postgresql", "pgbouncer", "ssh"]))
agente("correo", v(cpu=9, servicios=["postfix", "dovecot", "rspamd", "ssh"], actualizaciones={"pendientes": 4, "seguridad": 1, "reinicio": True}))
agente("sga", v(cpu=27, ram=32, ram_pct=64, servicios=["sga-api", "sga-lectores", "redis-server", "ssh"], fallidos=["sga-lectores"]))
agente("web-clientes", linux(DEB, 4, 14, 8, 52, [{"punto": "/", "gb": 80, "uso": 41}], ["docker", "containerd", "ssh"], virtual="lxc",
                             docker=[{"nombre": "portal", "imagen": "nginx:1.29", "puertos": ["443"]},
                                     {"nombre": "api", "imagen": "portal-api:3.4", "puertos": ["8080"]},
                                     {"nombre": "pdf", "imagen": "gotenberg:8", "puertos": [], "estado": "restarting", "detalle": "Restarting (1) 12 seconds ago"}]))
agente("monitor", linux(DEB, 2, 6, 4, 40, [{"punto": "/", "gb": 60, "uso": 33}], ["infra-panel", "ssh"], virtual="lxc"))
agente("vpn", linux(DEB, 2, 4, 2, 30, [{"punto": "/", "gb": 16, "uso": 29}], ["wg-quick@wg0", "ssh"], virtual="lxc"))
agente("ficheros", linux(DEB, 4, 7, 8, 38, [{"punto": "/", "gb": 32, "uso": 30}, {"punto": "/srv/compartido", "gb": 8000, "uso": 88, "dev": "/dev/rbd0", "crece_h": 0.01}],
                         ["smbd", "nmbd", "ssh"], virtual="lxc"))
agente("intranet", linux(DEB, 4, 11, 8, 57, [{"punto": "/", "gb": 300, "uso": 52}], ["docker", "containerd", "ssh"], virtual="lxc",
                         docker=[{"nombre": "nextcloud", "imagen": "nextcloud:31", "puertos": ["443"]}, {"nombre": "wiki", "imagen": "requarks/wiki:2", "puertos": ["3000"]},
                                 {"nombre": "onlyoffice", "imagen": "onlyoffice/documentserver:9", "puertos": ["8080"]}]))
agente("rrhh", v(cpu=6, servicios=["nginx", "rrhh-app", "mariadb", "ssh"], actualizaciones={"pendientes": 16, "seguridad": 5}))

# ---- almacenamiento y copias ----
nodo("backup-01", "backup-01", "servidor", "10.10.1.30", "core-2", agente=True, so="Proxmox Backup Server · copias diarias", modelo="Servidor 2U · 12× 16 TB")
agente("backup-01", linux("Proxmox Backup Server 4.0", 16, 8, 64, 44, [{"punto": "/", "gb": 100, "uso": 21},
                                                                    {"punto": "/datastore", "gb": 150000, "uso": 81}],
                          ["proxmox-backup", "proxmox-backup-proxy", "ssh"], fallidos=["proxmox-backup-proxy"]))
nodo("nas-externo", "NAS copia externa", "servidor", "10.10.1.31", "core-2", agente=True, so="NAS · copia 3-2-1 fuera del CPD")
agente("nas-externo", linux(DEB, 4, 3, 8, 35, [{"punto": "/", "gb": 32, "uso": 40}, {"punto": "/volume1", "gb": 64000, "uso": 77}], ["rsync", "smbd", "ssh"]))
red_sin_agente("sai-cpd", "SAI del CPD", "iot", "10.10.1.40", "core-2", modelo="SAI 10 kVA online")

# ---- sede central: oficinas ----
red_sin_agente("sw-of-1", "Switch oficinas P1", "switch", "10.10.10.2", "core-1", modelo="Switch PoE 48p", enlace="10G")
red_sin_agente("sw-of-2", "Switch oficinas P2", "switch", "10.10.10.3", "core-1", modelo="Switch PoE 48p", enlace="10G")
red_sin_agente("wifi-central", "Wi-Fi sede central", "extensor", "10.10.10.4", "sw-of-1", modelo="6 puntos de acceso Wi-Fi 6")
pcs = [("direccion", "Dirección", "sw-of-1"), ("finanzas-1", "Finanzas 1", "sw-of-1"), ("finanzas-2", "Finanzas 2", "sw-of-1"),
       ("compras", "Compras", "sw-of-1"), ("rrhh-pc", "RR. HH.", "sw-of-2"), ("comercial-1", "Comercial 1", "sw-of-2"),
       ("comercial-2", "Comercial 2", "sw-of-2"), ("atencion-1", "Atención cliente 1", "sw-of-2"), ("atencion-2", "Atención cliente 2", "sw-of-2"),
       ("it-admin", "Puesto IT", "sw-of-1")]
for i, (id, nombre, sw) in enumerate(pcs):
    nodo(id, nombre, "pc", f"10.10.10.{101 + i}", sw, agente=True, so="Ubuntu 24.04 Desktop")
    extra = {}
    if id == "finanzas-2":
        extra["discos"] = [{"punto": "/", "gb": 512, "uso": 93}]
    if id == "comercial-1":
        extra["actualizaciones"] = {"pendientes": 23, "seguridad": 7, "reinicio": True}
    agente(id, {**linux(UB, 8, 6 + i, 16, 45 + 2 * i, [{"punto": "/", "gb": 512, "uso": 35 + 3 * i, "dev": "/dev/nvme0n1p2"}],
                        ["ssh", "cups", "NetworkManager"], kbs=40), **extra})
red_sin_agente("impresora-p1", "Impresora P1", "iot", "10.10.10.60", "sw-of-1", modelo="Multifunción A3")
red_sin_agente("impresora-p2", "Impresora P2", "iot", "10.10.10.61", "sw-of-2", modelo="Multifunción A3")
red_sin_agente("portatil-gerencia", "Portátil gerencia", "pc", "10.10.10.150", "wifi-central", vivo=False, apagable=True)

# ---- almacén (logística) ----
red_sin_agente("sw-almacen-1", "Switch almacén 1", "switch", "10.20.0.2", "core-2", modelo="Switch industrial 24p", enlace="Fibra 10G")
red_sin_agente("sw-almacen-2", "Switch almacén 2 (muelles)", "switch", "10.20.0.3", "sw-almacen-1", vivo=False, modelo="Switch industrial 16p")
red_sin_agente("wifi-almacen", "Wi-Fi almacén", "extensor", "10.20.0.4", "sw-almacen-1", modelo="12 puntos de acceso industriales")
for i in range(1, 5):
    nodo(f"puesto-almacen-{i}", f"Puesto almacén {i}", "pc", f"10.20.0.{100 + i}", "sw-almacen-1", agente=True, so="Ubuntu 24.04 · puesto de expedición")
    agente(f"puesto-almacen-{i}", linux(UB, 4, 9, 8, 50, [{"punto": "/", "gb": 256, "uso": 40 + 5 * i}], ["ssh", "cups"], kbs=20))
for i in range(1, 4):
    red_sin_agente(f"etiquetadora-{i}", f"Etiquetadora {i}", "iot", f"10.20.0.{60 + i}", "sw-almacen-2", vivo=False)
for i in range(1, 4):
    red_sin_agente(f"terminal-rf-{i}", f"Terminal RF {i}", "movil", f"10.20.1.{10 + i}", "wifi-almacen", apagable=True, vivo=i != 3)
red_sin_agente("camaras", "Grabador de cámaras", "iot", "10.20.0.50", "sw-almacen-1", modelo="NVR 16 canales")

# ---- delegación remota por VPN ----
red_sin_agente("fw-delegacion", "Firewall delegación", "router", "10.30.0.1", "fw-1", enlace="VPN IPsec", modelo="Firewall sucursal")
red_sin_agente("sw-delegacion", "Switch delegación", "switch", "10.30.0.2", "fw-delegacion", modelo="Switch PoE 24p")
for i in range(1, 5):
    nodo(f"delegacion-{i}", f"Delegación PC {i}", "pc", f"10.30.0.{100 + i}", "sw-delegacion", agente=True, so="Ubuntu 24.04 Desktop")
    if i != 4:  # el 4 lleva horas sin mandar datos: «Sin datos del agente»
        agente(f"delegacion-{i}", linux(UB, 8, 7, 16, 48, [{"punto": "/", "gb": 512, "uso": 39}], ["ssh", "cups"], kbs=25))
red_sin_agente("impresora-del", "Impresora delegación", "iot", "10.30.0.60", "sw-delegacion")

H = "http://127.0.0.1:18096/"
MAL = "http://127.0.0.1:9/"
servicios = {"grupos": [
    {"nombre": "Negocio", "servicios": [
        {"id": "erp", "nombre": "ERP", "icono": "grafica", "host": "erp-app", "url": "https://erp.logistica-demo.example", "comprobar": H, "desc": "Pedidos, facturación y contabilidad"},
        {"id": "sga", "nombre": "Gestión de almacén", "icono": "caja", "host": "sga", "url": "https://sga.logistica-demo.example", "comprobar": H, "desc": "Ubicaciones, picking y expediciones"},
        {"id": "portal", "nombre": "Portal de clientes", "icono": "web", "host": "web-clientes", "url": "https://clientes.logistica-demo.example", "comprobar": MAL, "desc": "Seguimiento de envíos"},
        {"id": "bi", "nombre": "Informes BI", "icono": "grafica", "host": "bi-informes", "url": "https://bi.logistica-demo.example", "comprobar": MAL, "desc": "Cuadros de mando de dirección"}]},
    {"nombre": "Oficina", "servicios": [
        {"id": "correo-web", "nombre": "Correo", "icono": "correo", "host": "correo", "url": "https://correo.logistica-demo.example", "comprobar": H, "desc": "Correo corporativo"},
        {"id": "nube", "nombre": "Nextcloud", "icono": "nube", "host": "intranet", "url": "https://nube.logistica-demo.example", "comprobar": H, "desc": "Archivos compartidos"},
        {"id": "rrhh-web", "nombre": "Portal del empleado", "icono": "usuario", "host": "rrhh", "url": "https://rrhh.logistica-demo.example", "comprobar": H, "desc": "Nóminas y vacaciones"}]},
    {"nombre": "Sistemas", "servicios": [
        {"id": "pve", "nombre": "Clúster Proxmox", "icono": "servidor", "host": "pve-01", "url": "https://10.10.1.11:8006", "comprobar": H, "desc": "3 nodos"},
        {"id": "pbs", "nombre": "Copias de seguridad", "icono": "disco", "host": "backup-01", "url": "https://10.10.1.30:8007", "comprobar": MAL, "desc": "Copias diarias del CPD"},
        {"id": "vpn-s", "nombre": "VPN teletrabajo", "icono": "candado", "host": "vpn", "url": "", "comprobar": H, "desc": "WireGuard"}]}]}

json.dump({"nodos": nodos, "enlaces": []}, open(f"{out}/topologia.json", "w"), indent=1, ensure_ascii=False)
json.dump(servicios, open(f"{out}/servicios.json", "w"), indent=1, ensure_ascii=False)
for n in nodos:
    if n["id"] in equipos:
        equipos[n["id"]]["ip"] = n["ip"]
json.dump({"equipos": equipos}, open(f"{out}/simulador.json", "w"), indent=1, ensure_ascii=False)
print(len(nodos), "nodos,", len(equipos), "agentes")
