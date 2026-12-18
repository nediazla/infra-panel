#!/usr/bin/env python3
"""Resumen de Wazuh para el panel de infraestructura. Vive en el LXC wazuh: /opt/wazuh/resumen-panel.py
(copia versionada en infra-panel/wazuh/). Consulta el indexer local con la cuenta del propio Wazuh y lo envía
con el token del agente de este contenedor (/etc/infra-agente.conf). Cron /etc/cron.d/wazuh-panel:
  sin argumentos (cada 5 min): alertas de 24 h + nº de vulnerabilidades por equipo y gravedad → /api/wazuh
  --detalle (cada hora): por equipo, paquetes vulnerables (peor CVE de cada uno) y paquetes instalados → /api/wazuh_detalle"""
import base64, json, re, ssl, sys, urllib.request

COMPOSE = "/opt/wazuh/wazuh-docker/single-node/docker-compose.yml"
ALIAS = {"arch": "imac", "vpn-lxc": "vpn"}   # nombre del agente Wazuh → id del nodo en el panel
VULN_POR_EQUIPO = 60                         # paquetes vulnerables por equipo (los de mayor puntuación)

clave = re.search(r"INDEXER_PASSWORD=(\S+)", open(COMPOSE).read()).group(1)
conf = dict(l.strip().split("=", 1) for l in open("/etc/infra-agente.conf") if "=" in l)
sin_verificar = ssl._create_unverified_context()   # el indexer usa certificados propios


def buscar(indice, consulta):
    pet = urllib.request.Request(f"https://127.0.0.1:9200/{indice}/_search", json.dumps(consulta).encode(),
                                 {"Content-Type": "application/json",
                                  "Authorization": "Basic " + base64.b64encode(f"admin:{clave}".encode()).decode()})
    return json.load(urllib.request.urlopen(pet, timeout=60, context=sin_verificar))


def enviar(ruta, datos):
    pet = urllib.request.Request(conf["PANEL"] + ruta, json.dumps(datos).encode(),
                                 {"Content-Type": "application/json", "Authorization": "Bearer " + conf["TOKEN"]})
    urllib.request.urlopen(pet, timeout=30)


def eq(nombre):
    return ALIAS.get(nombre, nombre)


def resumen():
    r = buscar("wazuh-alerts-*", {
        "size": 0,
        "query": {"range": {"timestamp": {"gte": "now-24h"}}},
        "aggs": {
            "niveles": {"range": {"field": "rule.level", "ranges": [
                {"key": "baja", "to": 7}, {"key": "media", "from": 7, "to": 10},
                {"key": "alta", "from": 10, "to": 13}, {"key": "critica", "from": 13}]}},
            "importantes": {"filter": {"range": {"rule.level": {"gte": 7}}}, "aggs": {
                "equipos": {"terms": {"field": "agent.name", "size": 6}},
                "reglas": {"terms": {"field": "rule.description", "size": 5}}}},
        },
    })
    a = r["aggregations"]
    v = buscar("wazuh-states-vulnerabilities-*", {"size": 0, "aggs": {"ag": {"terms": {"field": "agent.name", "size": 500}, "aggs": {
        "sev": {"terms": {"field": "vulnerability.severity", "size": 6}}}}}})
    return {
        "total": r["hits"]["total"]["value"],
        "niveles": {b["key"]: b["doc_count"] for b in a["niveles"]["buckets"]},
        "equipos": [[b["key"], b["doc_count"]] for b in a["importantes"]["equipos"]["buckets"]],
        "reglas": [[b["key"], b["doc_count"]] for b in a["importantes"]["reglas"]["buckets"]],
        # «-» = CVE aún sin puntuar
        "vulns": {eq(b["key"]): {s["key"]: s["doc_count"] for s in b["sev"]["buckets"]} for b in v["aggregations"]["ag"]["buckets"]},
    }


def detalle():
    equipos = {}
    v = buscar("wazuh-states-vulnerabilities-*", {"size": 0, "aggs": {"ag": {"terms": {"field": "agent.name", "size": 500}, "aggs": {
        "pk": {"terms": {"field": "package.name", "size": VULN_POR_EQUIPO, "order": [{"max": "desc"}, {"_count": "desc"}]}, "aggs": {
            "max": {"max": {"field": "vulnerability.score.base"}},
            "top": {"top_hits": {"size": 1, "sort": [{"vulnerability.score.base": {"order": "desc", "missing": "_last"}}],
                                 "_source": ["package.version", "vulnerability.id", "vulnerability.severity"]}}}}}}}})
    for b in v["aggregations"]["ag"]["buckets"]:
        filas = []
        for p in b["pk"]["buckets"]:
            s = p["top"]["hits"]["hits"][0]["_source"]
            # [paquete, versión, peor CVE, gravedad, puntuación, nº de CVE]
            filas.append([p["key"], s["package"]["version"], s["vulnerability"]["id"], s["vulnerability"]["severity"],
                          round(p["max"]["value"], 1) if p["max"]["value"] is not None else None, p["doc_count"]])
        equipos.setdefault(eq(b["key"]), {})["vulns"] = filas
    # paquetes instalados, paginando con search_after
    despues = None
    while True:
        c = {"size": 5000, "_source": ["agent.name", "package.name", "package.version"],
             "sort": [{"agent.name": "asc"}, {"package.name": "asc"}, {"_id": "asc"}]}
        if despues:
            c["search_after"] = despues
        hits = buscar("wazuh-states-inventory-packages-*", c)["hits"]["hits"]
        if not hits:
            break
        for h in hits:
            s = h["_source"]
            equipos.setdefault(eq(s["agent"]["name"]), {}).setdefault("paquetes", []).append([s["package"]["name"], s["package"].get("version", "")])
        despues = hits[-1]["sort"]
    return {"equipos": equipos}


if "--detalle" in sys.argv:
    d = detalle()
    enviar("/api/wazuh_detalle", d)
    print(json.dumps({k: {x: len(y) for x, y in v.items()} for k, v in d["equipos"].items()}))
else:
    r = resumen()
    enviar("/api/wazuh", r)
    print(json.dumps(r, ensure_ascii=False))
