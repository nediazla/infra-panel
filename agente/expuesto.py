#!/usr/bin/env python3
"""Qué está abierto a Internet en el VPS de IONOS, en solo lectura (ss + ufw + Caddyfile por ssh vps).
Escribe expuesto.json para la tarjeta «Abierto a Internet» del panel y marca como «sin catalogar» cualquier dominio nuevo de Caddy.
Uso: expuesto.py [--salida expuesto.json] [--topologia topologia.json]   (sin --salida imprime el JSON)"""
import argparse, json, re, subprocess, sys, time

# Lo que sabemos de cada servicio; si Caddy sirve un dominio que no está aquí, sale «sin catalogar» y riesgo «revisar».
CATALOGO = {
    "nass.nd2tech.com": dict(servicio="File Browser + carpeta estática de Instagram", auth="Login de File Browser", riesgo="medio",
        notas="File Browser v2.63.23 está archivado (sin parches). El destino es work, que se suspende fuera de horario. Protección: fail2ban caddy-scanner (2 sondas/1 h → 1 día) + Wazuh 100432-436. Login: jail filebrowser."),
    "gym.nd2tech.com": dict(servicio="openGym (seguimiento de entrenos)", auth="Solo por invitación (INVITE_ONLY)", riesgo="bajo", notas="Protección: fail2ban caddy-scanner (2 sondas/1 h → 1 día) + Wazuh 100432-436."),
    "vault.nd2tech.com": dict(servicio="Vaultwarden (contraseñas)", auth="Cuenta propia; registro cerrado; /admin bloqueado desde Internet", riesgo="medio",
        notas="Dato crítico: mantener 2FA activo y el contenedor al día. Protección: fail2ban caddy-scanner (2 sondas/1 h → 1 día) + Wazuh 100432-436. Login sin jail propio (límite de Vaultwarden)."),
    "labs.nd2tech.com": dict(servicio="nd2tech Labs (labs de red, CT 131 labs)", auth="Registro abierto, pero cada alumno queda pendiente hasta que Nelson lo autoriza; /admin solo administradores",
        riesgo="medio", notas="App propia Node/Fastify; registro público expuesto a spam y fuerza bruta. Protección: fail2ban caddy-scanner (2 sondas/1 h → 1 día) + Wazuh 100432-436. Login con límite propio (429)."),
    "immich.nd2tech.com": dict(servicio="Immich (fotos)", auth="Cuenta propia de Immich", riesgo="medio",
        notas="Público desde 2026-12-15. Protección: fail2ban caddy-scanner (2 sondas/1 h → 1 día) + Wazuh 100432-436. Login: jail immich (5 fallos/10 min → 1 h)."),
}
PUERTOS = {
    ("tcp", 443): ("HTTPS (Caddy)", "bajo", "Termina TLS y reenvía a los dominios de arriba."),
    ("udp", 443): ("HTTP/3 (Caddy)", "bajo", "Mismo servicio por QUIC."),
    ("tcp", 80): ("HTTP (Caddy, ACME y redirección)", "bajo", "Solo certificados y redirección a HTTPS."),
    ("udp", 51820): ("WireGuard (hub de la VPN)", "bajo", "Autenticación por clave pública; sin respuesta a quien no tenga clave."),
}
FUERA = [dict(dominio="nd2tech.com", donde="IONOS (hosting web compartido, PHP + MySQL)", notas="Fuera del homelab; revisión de seguridad los días 1 y 15."),
         dict(dominio="nd2tech.com/dragon_boat", donde="IONOS (app del club)", notas="Subida manual por SFTP.")]

def parse_ss(texto):
    """'udp 0.0.0.0:51820' → {('udp', 51820)} solo de lo que escucha en todas las interfaces."""
    out = set()
    for l in texto.splitlines():
        p = l.split()
        if len(p) >= 2 and re.match(r"^(\*|0\.0\.0\.0|\[::\]):\d+$", p[1]):
            out.add((p[0], int(p[1].rsplit(":", 1)[1])))
    return out

def parse_ufw(texto):
    """Puertos permitidos desde cualquier sitio (no 'on wg0') y los limitados a una interfaz."""
    abiertos, limitados = set(), set()
    for l in texto.splitlines():
        m = re.match(r"^(\d+)(?:/(tcp|udp))?(?: \(v6\))?( on \S+)?\s+ALLOW\s", l.strip())
        if not m: continue
        puerto, proto, iface = int(m.group(1)), m.group(2), (m.group(3) or "").strip()
        for pr in ([proto] if proto else ["tcp", "udp"]):
            (limitados if iface else abiertos).add((pr, puerto))
    return abiertos, limitados

def parse_caddy(texto):
    """{dominio: {destinos:[...], bloquea_admin:bool, estatico:bool}} de los bloques de primer nivel del Caddyfile."""
    sitios, actual, prof = {}, None, 0
    for l in texto.splitlines():
        s = l.strip()
        if not s or s.startswith("#"):
            continue
        if prof == 0:
            m = re.match(r"^([A-Za-z0-9*.-]+\.[a-z]{2,})(?:\s*,.*)?\s*\{$", s)
            actual = sitios.setdefault(m.group(1), dict(destinos=[], bloquea_admin=False, estatico=False)) if m else None
        elif actual is not None:
            m = re.match(r"^reverse_proxy\s+(\S+)", s)
            if m and m.group(1) not in actual["destinos"]:
                actual["destinos"].append(m.group(1))
            if re.match(r"^respond\s+@admin\s+403", s):
                actual["bloquea_admin"] = True
            if s.startswith("file_server"):
                actual["estatico"] = True
        prof = max(0, prof + s.count("{") - s.count("}"))
    return sitios

def nombre_ip(destino, ip2nodo):
    ip = re.sub(r"^https?://", "", destino).split(":")[0]
    n = ip2nodo.get(ip)
    return f"{n} ({re.sub(r'^https?://', '', destino)})" if n else destino

def construir(ss, ufw, caddy, peers, ip2nodo, ahora=None):
    abiertos, limitados = parse_ufw(ufw)
    publicos = sorted(parse_ss(ss) & abiertos)
    sitios = parse_caddy(caddy)
    entradas = []
    for (proto, puerto) in publicos:
        nombre, riesgo, notas = PUERTOS.get((proto, puerto), (f"Puerto {puerto}/{proto}", "revisar", "Abierto y sin catalogar: ¿qué lo usa?"))
        if (proto, puerto) == (("udp"), 51820) and peers: notas += f" {peers} peers configurados."
        entradas.append(dict(id=f"{proto}-{puerto}", tipo="puerto", entrada=f"{puerto}/{proto}", servicio=nombre, destino="VPS", auth="", riesgo=riesgo, notas=notas))
    sin_catalogar = []
    for dom, v in sorted(sitios.items()):
        c = CATALOGO.get(dom)
        destino = ", ".join(nombre_ip(d, ip2nodo) for d in v["destinos"]) or ("estático en el VPS" if v["estatico"] else "—")
        if not c: sin_catalogar.append(dom)
        c = c or dict(servicio="Sin catalogar", auth="¿?", riesgo="revisar", notas="Dominio nuevo en Caddy: revisar qué es y quién puede entrar.")
        entradas.append(dict(id=dom, tipo="web", entrada=f"https://{dom}", servicio=c["servicio"], destino=destino, auth=c["auth"], riesgo=c["riesgo"],
                             notas=(c["notas"] + (" /admin bloqueado (403)." if v["bloquea_admin"] else "")).strip()))
    cerrados = [dict(nombre=f"{p}/{pr}", motivo="escucha pero el cortafuegos solo lo permite por una interfaz (wg0)") for pr, p in sorted(limitados) if (pr, p) in parse_ss(ss)]
    return dict(ts=int(ahora or time.time()), fuente="VPS IONOS: ss + ufw + Caddyfile (solo lectura)", entradas=entradas,
                cerrados=cerrados, fuera_del_homelab=FUERA, sin_catalogar=sin_catalogar)

def ssh(cmd):
    r = subprocess.run(["ssh", "-n", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", "vps", cmd], capture_output=True, text=True, timeout=60)
    if r.returncode != 0: raise RuntimeError(f"ssh vps falló: {r.stderr.strip()[:150]}")
    return r.stdout

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--salida"); ap.add_argument("--topologia")
    a = ap.parse_args()
    ip2nodo = {}
    if a.topologia:
        ip2nodo = {n["ip"]: n["nombre"] for n in json.load(open(a.topologia))["nodos"] if n.get("ip")}
    ss = ssh("sudo ss -tulnH | awk '{print $1,$5}'"); ufw = ssh("sudo ufw status"); caddy = ssh("sudo cat /etc/caddy/Caddyfile")
    peers = len(ssh("sudo wg show wg0 peers").split())
    d = construir(ss, ufw, caddy, peers, ip2nodo)
    txt = json.dumps(d, ensure_ascii=False, indent=1)
    if a.salida: open(a.salida, "w").write(txt + "\n"); print(f"escrito {a.salida}: {len(d['entradas'])} entradas, sin catalogar: {d['sin_catalogar'] or 'ninguna'}")
    else: print(txt)

if __name__ == "__main__":
    try: main()
    except Exception as e: print("error:", e, file=sys.stderr); sys.exit(1)
