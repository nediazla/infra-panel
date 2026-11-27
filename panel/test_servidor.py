"""Pruebas sin red. Ejecutar: python3 -m unittest -v test_servidor."""
import json
import os
import shutil
import subprocess
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import servidor


def alerta(nivel, texto):
    return {"nivel": nivel, "texto": texto}


def reporte():
    return {
        "recibido": 1000, "cpu": 0,
        "memoria": {"usada": 0, "total": 100},
        "discos": [], "servicios": [], "actualizaciones": {},
        "temperaturas": [],
    }


class AlertasDeTests(unittest.TestCase):
    def setUp(self):
        self.reloj = patch.object(servidor.time, "time", return_value=1000)
        self.reloj.start()
        self.addCleanup(self.reloj.stop)
        self.ilo = patch.object(servidor, "ilo", {})
        self.ilo.start()
        self.addCleanup(self.ilo.stop)
        self.nodo = {"id": "ejemplo", "agente": True}
        self.rep = reporte()

    def evaluar(self):
        return servidor.alertas_de(self.nodo, self.rep, None, None)

    def test_reporte_sano(self):
        self.assertEqual(self.evaluar(), [])

    def test_cpu_umbral_estricto(self):
        for valor, esperado in ((89, []), (90, []), (91, [alerta("aviso", "CPU al 91%")])):
            with self.subTest(cpu=valor):
                self.rep["cpu"] = valor
                self.assertEqual(self.evaluar(), esperado)

    def test_memoria_umbral_estricto(self):
        for valor, esperado in ((89, []), (90, []), (91, [alerta("aviso", "RAM al 91%")])):
            with self.subTest(usada=valor):
                self.rep["memoria"]["usada"] = valor
                self.assertEqual(self.evaluar(), esperado)

    def test_disco_umbrales_aviso_y_critico(self):
        for uso, nivel in ((84, None), (85, None), (86, "aviso"), (95, "aviso"), (96, "critico")):
            with self.subTest(uso=uso):
                self.rep["discos"] = [{"punto": "/", "usado": uso, "total": 100}]
                esperado = [alerta(nivel, f"Disco / al {uso}%")] if nivel else []
                self.assertEqual(self.evaluar(), esperado)

    def test_varios_discos(self):
        self.rep["discos"] = [
            {"punto": "/", "usado": 86, "total": 100},
            {"punto": "/datos", "usado": 96, "total": 100},
        ]
        self.assertEqual(self.evaluar(), [alerta("aviso", "Disco / al 86%"),
                                        alerta("critico", "Disco /datos al 96%")])

    def test_temperatura_umbral_estricto(self):
        for valor in (84, 85, 86):
            with self.subTest(c=valor):
                self.rep["temperaturas"] = [{"sensor": "CPU", "c": valor}]
                esperado = [alerta("aviso", "Temperatura CPU 86 °C")] if valor > 85 else []
                self.assertEqual(self.evaluar(), esperado)

    def test_agente_sin_reporte(self):
        for rep in (None, {}):
            with self.subTest(rep=rep):
                self.rep = rep
                self.assertEqual(self.evaluar(), [alerta("aviso", "Agente sin instalar")])

    def test_antiguedad_limite_y_reporte_caducado(self):
        self.rep["cpu"] = 99
        for edad in (servidor.OFFLINE_S - 1, servidor.OFFLINE_S, servidor.OFFLINE_S + 1):
            with self.subTest(edad=edad):
                self.rep["recibido"] = 1000 - edad
                esperado = ([alerta("critico", "Sin datos del agente (caído o apagado)")]
                            if edad > servidor.OFFLINE_S else [alerta("aviso", "CPU al 99%")])
                self.assertEqual(self.evaluar(), esperado)

    def test_ping_caido_segun_tipo(self):
        for tipo, nivel in (("servidor", "critico"), ("iot", "aviso"), ("desconocido", "aviso")):
            with self.subTest(tipo=tipo):
                nodo = {"ip": "192.0.2.1", "tipo": tipo}
                self.assertEqual(servidor.alertas_de(nodo, None, {"ok": False}, None),
                                 [alerta(nivel, "No responde a ping")])

    def test_ping_sin_alerta(self):
        for nodo, ping in (
            ({"ip": "192.0.2.1", "tipo": "servidor"}, {"ok": True}),
            ({"ip": "192.0.2.1", "tipo": "servidor"}, None),
            ({"ip": "192.0.2.1", "apagable": True}, {"ok": False}),
            ({}, {"ok": False}),
        ):
            with self.subTest(nodo=nodo, ping=ping):
                self.assertEqual(servidor.alertas_de(nodo, None, ping, None), [])

    def test_ping_caido_no_sustituye_reporte_del_agente(self):
        self.assertEqual(servidor.alertas_de(self.nodo, self.rep, {"ok": False}, None), [])

    def test_error_snmp(self):
        self.assertEqual(servidor.alertas_de({"snmp": True}, None, None, {"error": "sin respuesta"}),
                         [alerta("aviso", "SNMP: sin respuesta")])

    def test_integra_alertas_ilo_sin_reporte(self):
        servidor.ilo["ejemplo"] = {"error": "sin respuesta"}
        self.assertEqual(servidor.alertas_de({"id": "ejemplo", "ilo": True}, None, None, None),
                         [alerta("aviso", "iLO: sin respuesta")])

    def test_memoria_total_cero(self):
        self.rep["memoria"] = {"usada": 0, "total": 0}
        self.assertEqual(self.evaluar(), [])

    def test_disco_total_cero(self):
        self.rep["discos"] = [{"punto": "/", "usado": 0, "total": 0}]
        self.assertEqual(self.evaluar(), [])

    def test_totales_cero_no_ocultan_otras_alertas(self):
        self.rep["memoria"] = {"usada": 10, "total": 0}
        self.rep["discos"] = [{"punto": "/vacio", "usado": 10, "total": 0},
                              {"punto": "/datos", "usado": 96, "total": 100}]
        self.rep["cpu"] = 99
        self.assertEqual(self.evaluar(), [alerta("aviso", "CPU al 99%"),
                                        alerta("critico", "Disco /datos al 96%")])


class VistasWebTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which("node"), "Node no está instalado")
    def test_render_local_hosts_y_ruta_retirada(self):
        resultado = subprocess.run(["node", str(Path(__file__).with_name("test_web.cjs"))],
                                   capture_output=True, text=True, timeout=15)
        self.assertEqual(resultado.returncode, 0, resultado.stdout + resultado.stderr)


class EstadoProxmoxTests(unittest.TestCase):
    def setUp(self):
        self.topo = {"nodos": [
            {"id": "dl380", "nombre": "DL380", "tipo": "hipervisor", "ilo": True},
            {"id": "proxmox2", "nombre": "proxmox2", "tipo": "hipervisor", "apagable": True},
            {"id": "colibri", "nombre": "colibri", "tipo": "lxc", "padre": "proxmox2",
             "descripcion": "IA local (API 127.0.0.1:8000)"},
        ]}
        self.reps = {n: reporte() for n in ("dl380", "proxmox2")}
        for nombre, vmid, tipo, host in (("unifi", 100, "qemu", "dl380"),
                                        ("colibri", 124, "lxc", "proxmox2")):
            self.reps[host]["proxmox"] = {"vms": [{"nombre": nombre, "vmid": vmid, "tipo": tipo,
                "macs": [], "estado": "running", "arranque": True, "cpu": 0}]}
        for objeto, atributo, valor in (
            (servidor.TOPO, "get", lambda: self.topo),
            (servidor.REDES, "get", lambda: []),
            (servidor.SERVICIOS, "get", lambda: {"grupos": []}),
            (servidor.WAZUH, "get", lambda: None),
            (servidor.time, "time", lambda: 1000),
            (servidor, "reportes", self.reps), (servidor, "pings", {}),
            (servidor, "snmp", {}), (servidor, "ilo", {}),
        ):
            parche = patch.object(objeto, atributo, valor)
            parche.start()
            self.addCleanup(parche.stop)

    def test_velocidad_real_del_enlace_junto_al_puerto(self):
        self.topo["nodos"] += [
            {"id": "sw", "nombre": "Sw", "tipo": "switch"},
            {"id": "srv", "nombre": "Srv", "tipo": "equipo", "padre": "sw", "mac": "aa:bb:cc:00:00:01"},
            {"id": "caido", "nombre": "Caido", "tipo": "equipo", "padre": "sw", "mac": "aa:bb:cc:00:00:02"}]
        servidor.snmp["sw"] = {"macs": {"aa:bb:cc:00:00:01": "Gi3/0/20", "aa:bb:cc:00:00:02": "Gi3/0/5"},
            "puertos": [{"nombre": "Gi3/0/20", "up": True, "velocidad": 1000}, {"nombre": "Gi3/0/5", "up": False, "velocidad": 100}]}
        nodos = {n["id"]: n for n in servidor.estado()["nodos"]}
        self.assertEqual((nodos["srv"]["enlace"], nodos["srv"]["enlace_vel"]), ("Gi3/0/20", 1000))
        self.assertEqual(nodos["caido"]["enlace_vel"], 0)   # puerto caído: sin velocidad, no se inventa una

    def test_velocidad_puerto_sin_datos(self):
        self.assertEqual(servidor.velocidad_puerto(None, "Gi1/0/1"), 0)
        self.assertEqual(servidor.velocidad_puerto({"puertos": []}, "Gi1/0/1"), 0)

    def test_redes_en_estado(self):
        redes = [{"id": "lan", "vlan": None}]
        with patch.object(servidor.REDES, "get", return_value=redes):
            self.assertEqual(servidor.estado()["redes"], redes)

    def test_api_estado_incluye_redes(self):
        h = object.__new__(servidor.H)
        h.path = "/api/estado"
        h.headers = {}
        respuestas = []
        h.responder = lambda codigo, cuerpo: respuestas.append((codigo, cuerpo))
        redes = [{"id": "lan", "nombre": "LAN", "vlan": None}]
        with patch.object(servidor, "sesion_valida", return_value=True), patch.object(servidor.REDES, "get", return_value=redes):
            h.do_GET()
        self.assertEqual(respuestas[0][0], 200)
        self.assertEqual(respuestas[0][1]["redes"], redes)

    def test_redes_ausentes(self):
        with tempfile.TemporaryDirectory() as carpeta, patch.object(servidor, "DATOS", carpeta):
            with patch.object(servidor, "REDES", servidor.Json("redes.json", [])):
                self.assertEqual(servidor.estado()["redes"], [])

    def test_invitados_cuelgan_del_host_que_reporta(self):
        nodos = {n["id"]: n for n in servidor.estado()["nodos"]}
        self.assertEqual(nodos["dl380/vm100"]["padre"], "dl380")
        self.assertEqual(nodos["dl380/vm100"]["tipo"], "vm")
        self.assertEqual(nodos["colibri"]["padre"], "proxmox2")
        self.assertEqual(nodos["colibri"]["tipo"], "lxc")
        self.assertEqual(nodos["colibri"]["vm"]["vmid"], 124)
        self.assertEqual(nodos["colibri"]["descripcion"], "IA local (API 127.0.0.1:8000)")
        self.assertNotIn("web", nodos["colibri"])

    def test_solo_dos_hosts_en_el_estado_y_resumen(self):
        estado = servidor.estado()
        hosts = {n["id"] for n in estado["nodos"] if n["tipo"] == "hipervisor"}
        self.assertEqual(hosts, {"dl380", "proxmox2"})
        self.assertEqual(estado["resumen"]["total"], 4)  # dos hosts y dos invitados

    def test_host_sin_invitados_y_sin_reporte(self):
        self.reps.clear()
        self.assertEqual(len(servidor.estado()["nodos"]), 3)

    def test_gpu_opcional_en_estado(self):
        gpu = dict(nombre="RTX 3060", util=0, vram_usada=0, vram_total=12288,
                   temp=40, watts=20, limite_w=170)
        self.reps["dl380"]["gpus"] = [gpu]
        nodos = {n["id"]: n for n in servidor.estado()["nodos"]}
        self.assertEqual(nodos["dl380"]["gpus"], [gpu])
        self.assertNotIn("gpus", nodos["proxmox2"])

    def test_expuesto_por_defecto_vacio_y_con_datos(self):
        self.assertEqual(servidor.estado()["expuesto"], {"entradas": []})
        servidor.EXPUESTO.datos, servidor.EXPUESTO.mtime = {"entradas": [{"id": "x"}]}, None
        servidor.EXPUESTO.ruta = "/nonexistente/expuesto.json"   # sin fichero devuelve el valor por defecto
        self.assertEqual(servidor.estado()["expuesto"], {"entradas": []})

    def test_ilo_se_conserva_en_el_host_proxmox(self):
        servidor.ilo["dl380"] = {"error": "sin respuesta"}
        host = next(n for n in servidor.estado()["nodos"] if n["id"] == "dl380")
        self.assertEqual(host["ilo_datos"], {"error": "sin respuesta"})


class ServiciosLocalesTests(unittest.TestCase):
    def test_sin_url_no_intenta_http(self):
        with patch.object(servidor.ABRIR_SIN_REDIR, "open") as abrir:
            for url in (None, ""):
                self.assertIsNone(servidor.comprobar_servicio({"nombre": "IA local", "url": url}))
            self.assertIsNone(servidor.comprobar_servicio({"nombre": "IA local"}))
            abrir.assert_not_called()

    def test_comprobacion_independiente_del_enlace_publico(self):
        with patch.object(servidor.ABRIR_SIN_REDIR, "open") as abrir:
            abrir.return_value.status = 200
            resultado = servidor.comprobar_servicio({"comprobar": "http://example.test/health"})
            self.assertTrue(resultado["ok"])
            self.assertEqual(abrir.call_args.args[0].full_url, "http://example.test/health")


class AlertasIloTests(unittest.TestCase):
    def setUp(self):
        self.il = {"salud": "OK", "encendido": "On", "fuentes": [], "ventiladores": [], "temps": []}

    def evaluar(self):
        resultado = []
        servidor.alertas_ilo(resultado, self.il)
        return resultado

    def test_salud_normal_o_desconocida(self):
        for salud in ("OK", "–"):
            with self.subTest(salud=salud):
                self.il["salud"] = salud
                self.assertEqual(self.evaluar(), [])

    def test_error_termina_sin_exigir_otros_campos(self):
        resultado = [alerta("info", "previa")]
        servidor.alertas_ilo(resultado, {"error": "sin respuesta"})
        self.assertEqual(resultado, [alerta("info", "previa"), alerta("aviso", "iLO: sin respuesta")])

    def test_salud_anomala(self):
        for salud, nivel in (("Critical", "critico"), ("Warning", "aviso")):
            with self.subTest(salud=salud):
                self.il["salud"] = salud
                self.assertEqual(self.evaluar(), [alerta(nivel, f"Salud del servidor: {salud}")])

    def test_servidor_apagado(self):
        self.il["encendido"] = "Off"
        self.assertEqual(self.evaluar(), [alerta("info", "Servidor apagado (la iLO responde)")])

    def test_fuentes(self):
        for estado, salud in (("Enabled", "OK"), ("Disabled", "OK"), ("Enabled", "Warning")):
            with self.subTest(estado=estado, salud=salud):
                self.il["fuentes"] = [{"nombre": "Fuente 1", "estado": estado, "salud": salud}]
                esperado = [] if (estado, salud) == ("Enabled", "OK") else [
                    alerta("critico", f"Fuente 1: {salud} ({estado})")]
                self.assertEqual(self.evaluar(), esperado)

    def test_ventiladores(self):
        for salud in ("OK", "Warning", "Critical"):
            with self.subTest(salud=salud):
                self.il["ventiladores"] = [{"nombre": "Ventilador 1", "salud": salud}]
                esperado = [] if salud == "OK" else [alerta("critico", f"Ventilador 1: {salud}")]
                self.assertEqual(self.evaluar(), esperado)

    def test_temperatura_margen_inclusivo_y_sin_limite(self):
        for c, limite, dispara in ((84, 90, False), (85, 90, True), (90, 90, True),
                                   (99, None, False), (99, 0, False)):
            with self.subTest(c=c, limite=limite):
                self.il["temps"] = [{"sensor": "Entrada", "c": c, "critico": limite}]
                esperado = [alerta("critico", f"Temperatura Entrada {c} °C (límite {limite} °C)")] if dispara else []
                self.assertEqual(self.evaluar(), esperado)


class NombreClienteTests(unittest.TestCase):
    def test_nombre_vacio(self):
        for cliente in ({}, {"name": None}, {"name": ""}, {"name": "   "}):
            with self.subTest(cliente=cliente):
                self.assertEqual(servidor.nombre_cliente(cliente), "")

    def test_elimina_sufijo_hexadecimal(self):
        for nombre in ("Galaxy-Tab-A11 59:06", "  Galaxy-Tab-A11 AB:CD  "):
            with self.subTest(nombre=nombre):
                self.assertEqual(servidor.nombre_cliente({"name": nombre}), "Galaxy-Tab-A11")

    def test_descarta_mac_completa(self):
        for nombre in ("aa:bb:cc:dd:ee:ff", "  AA:BB:CC:DD:EE:FF  "):
            with self.subTest(nombre=nombre):
                self.assertEqual(servidor.nombre_cliente({"name": nombre}), "")

    def test_conserva_nombre_y_sufijos_no_mac(self):
        for nombre in ("Equipo oficina", "Equipo GG:HH", "Equipo ab:cd extra", "Equipoab:cd"):
            with self.subTest(nombre=nombre):
                self.assertEqual(servidor.nombre_cliente({"name": f"  {nombre}  "}), nombre)


class JsonTests(unittest.TestCase):
    def setUp(self):
        temporal = tempfile.TemporaryDirectory()
        self.addCleanup(temporal.cleanup)
        parche = patch.object(servidor, "DATOS", temporal.name)
        parche.start()
        self.addCleanup(parche.stop)
        self.fichero = servidor.Json("ejemplo.json", {"defecto": True})
        self.ruta = Path(self.fichero.ruta)

    def escribir(self, datos, mtime):
        self.ruta.write_text(json.dumps(datos), encoding="utf-8")
        os.utime(self.ruta, (mtime, mtime))

    def test_ausente_devuelve_defecto(self):
        self.assertEqual(self.fichero.get(), {"defecto": True})

    def test_primera_lectura(self):
        self.escribir({"version": 1}, 1000)
        self.assertEqual(self.fichero.get(), {"version": 1})
        self.assertEqual(self.fichero.mtime, 1000)

    def test_mismo_mtime_conserva_cache_sin_abrir(self):
        self.escribir({"version": 1}, 1000)
        primero = self.fichero.get()
        self.escribir({"version": 2}, 1000)
        with patch("builtins.open", side_effect=AssertionError("No debe releer")):
            self.assertIs(self.fichero.get(), primero)
        self.assertEqual(primero, {"version": 1})

    def test_mtime_distinto_recarga_incluso_si_retrocede(self):
        self.escribir({"version": 1}, 1000)
        self.fichero.get()
        for version, mtime in ((2, 2000), (3, 1500)):
            with self.subTest(mtime=mtime):
                self.escribir({"version": version}, mtime)
                self.assertEqual(self.fichero.get(), {"version": version})
                self.assertEqual(self.fichero.mtime, mtime)

    def test_borrado_y_reaparicion(self):
        self.escribir({"version": 1}, 1000)
        self.fichero.get()
        self.ruta.unlink()
        self.assertEqual(self.fichero.get(), {"defecto": True})
        self.escribir({"version": 2}, 2000)
        self.assertEqual(self.fichero.get(), {"version": 2})

    def test_guardar_y_recargar(self):
        self.escribir({"version": 1}, 1000)
        self.fichero.get()
        self.fichero.guardar({"nombre": "ejemplo español"})
        os.utime(self.ruta, (2000, 2000))
        self.assertFalse(Path(str(self.ruta) + ".tmp").exists())
        self.assertEqual(self.fichero.get(), {"nombre": "ejemplo español"})


class GpuTests(unittest.TestCase):
    def setUp(self):
        temporal = tempfile.TemporaryDirectory()
        self.addCleanup(temporal.cleanup)
        for atributo, valor in (("DATOS", temporal.name), ("_esquema_listo", False), ("reportes", {})):
            parche = patch.object(servidor, atributo, valor)
            parche.start()
            self.addCleanup(parche.stop)
        abrir_db = servidor.db
        def db_prueba():
            conexion = abrir_db()
            self.addCleanup(conexion.close)
            return conexion
        parche_db = patch.object(servidor, "db", db_prueba)
        parche_db.start()
        self.addCleanup(parche_db.stop)
        self.gpu = dict(nombre="RTX 3060", util=25, vram_usada=3072, vram_total=12288,
                        temp=50, watts=75.5, limite_w=170)

    def enviar(self, gpus=None):
        rep = dict(reporte(), red=[])
        if gpus is not None:
            rep["gpus"] = gpus
        h = object.__new__(servidor.H)
        h.path = "/api/reporte"
        h.headers = {"Authorization": "Bearer prueba"}
        h.client_address = ("127.0.0.1", 0)
        h.cuerpo = lambda: rep
        respuestas = []
        h.responder = lambda codigo, cuerpo: respuestas.append(codigo)
        with patch.object(servidor.AGENTES, "get", return_value={"work": "prueba"}):
            h.do_POST()
        return respuestas[0]

    def test_reporte_sin_gpu(self):
        self.assertEqual(self.enviar(), 200)
        self.assertNotIn("gpus", servidor.reportes["work"])
        self.assertIsNone(servidor.historia("work", 1)[0]["gpu"])

    def test_reporte_varias_gpu_historia_y_panorama(self):
        self.assertEqual(self.enviar([self.gpu, dict(self.gpu, util=99)]), 200)
        self.assertEqual(len(servidor.reportes["work"]["gpus"]), 2)
        for fila in (servidor.historia("work", 1)[0], servidor.panorama(1)["hosts"]["work"][0]):
            self.assertEqual([fila[k] for k in ("gpu", "vram", "gpu_temp", "gpu_w")], [25, 25, 50, 75.5])

    def test_rechaza_tipos_y_numeros_invalidos_antes_de_guardar(self):
        for campo, valor in (("util", True), ("util", "25"), ("util", -1), ("util", 101),
                             ("temp", float("nan")), ("watts", float("inf")),
                             ("vram_total", 0), ("vram_usada", 20000), ("nombre", [])):
            with self.subTest(campo=campo, valor=valor):
                self.assertEqual(self.enviar([dict(self.gpu, **{campo: valor})]), 400)
                self.assertEqual(servidor.reportes, {})
        for valor in ({}, "gpu", [None], [self.gpu] * 33):
            self.assertEqual(self.enviar(valor), 400)

    def test_lista_vacia(self):
        self.assertEqual(self.enviar([]), 200)
        self.assertIsNone(servidor.historia("work", 1)[0]["vram"])

    def test_migracion_conserva_filas_indices_y_null(self):
        import sqlite3
        ruta = os.path.join(servidor.DATOS, "historia.sqlite")
        conexion = sqlite3.connect(ruta)
        self.addCleanup(conexion.close)
        with conexion as c:
            c.execute("CREATE TABLE m (host TEXT, ts INTEGER, cpu REAL, mem REAL, disco REAL, rx INTEGER, tx INTEGER, ping REAL)")
            c.execute("INSERT INTO m VALUES ('viejo', ?, 42, 30, 20, 1, 2, 3)", (int(servidor.time.time()),))
        for _ in range(2):
            servidor._esquema_listo = False
            with servidor.db() as c:
                self.assertEqual(c.execute("SELECT host, cpu, gpu, vram, gpu_temp, gpu_w FROM m").fetchall(),
                                 [("viejo", 42, None, None, None, None)])
                self.assertIn("m_host_ts", {f[1] for f in c.execute("PRAGMA index_list(m)")})
        self.assertIsNone(servidor.historia("viejo", 1)[0]["gpu"])


if __name__ == "__main__":
    unittest.main()


class MemoriaSnmpTests(unittest.TestCase):
    def leer(self, valores):
        with patch.object(servidor, 'walk', side_effect=lambda _ip, _com, oid: valores.get(oid, {})):
            return servidor.leer_snmp({'ip': '192.0.2.1', 'snmp': 'test'}, None)

    def valores(self):
        return {'1.3.6.1.2.1.1': {'1.0': 'Cisco de prueba'},
                servidor.OID['cpu5']: {'1': '0'},
                servidor.OID['temp']: {'1': '52', '2': '22'}}

    def test_memoria_pool_router(self):
        v = self.valores()
        v[servidor.OID['memPoolUsada']] = {'1': '25', '2': '5', '3': '999'}
        v[servidor.OID['memPoolLibre']] = {'1': '50', '2': '20'}
        d = self.leer(v)
        self.assertEqual(d['mem'], 30 / 100 * 100)
        self.assertEqual(d['cpu'], 0)
        self.assertEqual(d['temps'], [52, 22])

    def test_memoria_original_prioritaria(self):
        v = self.valores()
        v[servidor.OID['memUsada']] = {'1': '40'}
        v[servidor.OID['memLibre']] = {'1': '60'}
        v[servidor.OID['memPoolUsada']] = {'1': '90'}
        v[servidor.OID['memPoolLibre']] = {'1': '10'}
        self.assertEqual(self.leer(v)['mem'], 40)

    def test_ausencia_no_se_convierte_en_cero(self):
        self.assertIsNone(self.leer(self.valores())['mem'])


class ProxySeguridadTests(unittest.TestCase):
    """/seguridad/* se reenvía a la app Next.js solo con sesión válida del panel."""

    @classmethod
    def setUpClass(cls):
        import http.client as hc
        import threading
        from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
        cls.hc = hc
        cls.suelta = threading.Event()

        class Origen(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                if self.path == "/seguridad/ok?x=1":
                    self.send_response(200)
                    self.send_header("Content-Type", "text/plain")
                    self.send_header("Set-Cookie", "ajena=1")
                    self.send_header("Cache-Control", "public, max-age=60")
                    self.end_headers()
                    self.wfile.write(b"hola")
                elif self.path == "/seguridad/eco":
                    self.send_response(200)
                    self.end_headers()
                    self.wfile.write(self.headers.get("X-Panel-Secreto", "-").encode())
                elif self.path == "/seguridad/":
                    self.send_response(308)
                    self.send_header("Location", f"http://127.0.0.1:{cls.origen.server_port}/seguridad")
                    self.end_headers()
                elif self.path == "/seguridad/stream":
                    self.send_response(200)
                    self.send_header("Content-Type", "text/event-stream")
                    self.end_headers()
                    self.wfile.write(b"data: 1\n\n")
                    self.wfile.flush()
                    cls.suelta.wait(5)
                    self.wfile.write(b"data: 2\n\n")
                else:
                    self.send_response(404)
                    self.end_headers()

        cls.origen = ThreadingHTTPServer(("127.0.0.1", 0), Origen)
        cls.panel = ThreadingHTTPServer(("127.0.0.1", 0), servidor.H)
        for s in (cls.origen, cls.panel):
            threading.Thread(target=s.serve_forever, daemon=True).start()
        cls.url = patch.object(servidor, "SEGURIDAD_URL", f"http://127.0.0.1:{cls.origen.server_port}")
        cls.config = patch.object(servidor, "CONFIG", type("C", (), {"get": staticmethod(lambda: {"secreto": "prueba"})})())
        cls.url.start()
        cls.config.start()

    @classmethod
    def tearDownClass(cls):
        cls.url.stop()
        cls.config.stop()
        cls.suelta.set()
        for s in (cls.origen, cls.panel):
            s.shutdown()
            s.server_close()

    def pedir(self, ruta, cookie=True):
        con = self.hc.HTTPConnection("127.0.0.1", self.panel.server_port, timeout=10)
        cab = {"Cookie": f"infra_sesion={servidor.firmar(int(servidor.time.time()) + 3600)}"} if cookie else {}
        con.request("GET", ruta, headers=cab)
        return con, con.getresponse()

    def test_sin_sesion_401_y_no_llega_al_origen(self):
        con, r = self.pedir("/seguridad/ok?x=1", cookie=False)
        self.assertEqual(r.status, 401)
        con.close()

    def test_con_sesion_pasa_cuerpo_y_cabeceras_seguras(self):
        con, r = self.pedir("/seguridad/ok?x=1")
        self.assertEqual((r.status, r.read()), (200, b"hola"))
        self.assertEqual(r.getheader("Content-Type"), "text/plain")
        self.assertIsNone(r.getheader("Set-Cookie"))  # no se filtran cookies del origen
        self.assertEqual(r.getheader("Cache-Control"), "private, max-age=60")
        self.assertEqual(r.getheader("Content-Security-Policy"), "frame-ancestors 'self'")
        con.close()

    def test_secreto_compartido_se_envia_solo_si_existe(self):
        with patch.object(servidor.H, "secreto_seguridad", return_value="s3creto"):
            con, r = self.pedir("/seguridad/eco")
            self.assertEqual(r.read(), b"s3creto")
            con.close()
        with patch.object(servidor.H, "secreto_seguridad", return_value=""):
            con, r = self.pedir("/seguridad/eco")
            self.assertEqual(r.read(), b"-")  # sin fichero, no se manda cabecera
            con.close()

    def test_redireccion_vuelve_a_pasar_por_el_panel(self):
        con, r = self.pedir("/seguridad/")
        self.assertEqual((r.status, r.getheader("Location")), (308, "/seguridad"))  # relativa, no la dirección interna
        con.close()

    def test_estado_del_origen_se_respeta(self):
        con, r = self.pedir("/seguridad/no-existe")
        self.assertEqual(r.status, 404)
        con.close()

    def test_origen_caido_da_502(self):
        with patch.object(servidor, "SEGURIDAD_URL", "http://127.0.0.1:9"):
            con, r = self.pedir("/seguridad/ok?x=1")
            self.assertEqual(r.status, 502)
            con.close()

    def test_prefijo_exacto_otras_rutas_no_se_reenvian(self):
        con, r = self.pedir("/seguridadx")
        self.assertEqual(r.status, 404)  # cae en el servidor de ficheros estáticos, no en el proxy
        con.close()

    def test_el_flujo_en_directo_no_se_retiene(self):
        self.suelta.clear()
        con, r = self.pedir("/seguridad/stream")
        self.assertEqual(r.status, 200)
        self.assertEqual(r.fp.readline(), b"data: 1\n")  # llega antes de que el origen termine
        self.suelta.set()
        con.close()


def resumen_scrutiny(estado=0, temp=37, fecha="1970-01-01T00:16:40Z", host="dl380"):
    return {"data": {"summary": {"u1": {
        "device": {"archived": False, "device_name": "sda", "device_type": "cciss,0", "model_name": "Lexar 512GB SSD",
                   "serial_number": "J1", "capacity": 512110190592, "device_status": estado, "host_id": host},
        "smart": {"collector_date": fecha, "temp": temp, "power_on_hours": 11446},
        "temp_history": [{"temp": 35}, {"temp": 39}],
    }, "u2": {"device": {"archived": True, "host_id": host}, "smart": {}}}}}


class ScrutinyTests(unittest.TestCase):
    def setUp(self):
        self.sc = patch.object(servidor, "scrutiny", {})
        self.sc.start()
        self.addCleanup(self.sc.stop)

    def poner(self, **kw):
        servidor.scrutiny = {"ts": 1000, "hosts": servidor.resumir_scrutiny(resumen_scrutiny(**kw))}

    def alertas(self, ahora=1000):
        a = []
        servidor.alertas_scrutiny(a, servidor.scrutiny_de({"id": "dl380", "scrutiny": True}), ahora)
        return a

    def test_resumen_ignora_archivados_y_convierte_fecha(self):
        d = servidor.resumir_scrutiny(resumen_scrutiny())["dl380"]
        self.assertEqual(len(d), 1)
        self.assertEqual((d[0]["tipo"], d[0]["lectura"], d[0]["temp_min"], d[0]["temp_max"]), ("cciss,0", 1000, 35, 39))

    def test_nodo_sin_scrutiny_o_sin_lectura(self):
        self.assertIsNone(servidor.scrutiny_de({"id": "dl380"}))
        self.assertIsNone(servidor.scrutiny_de({"id": "dl380", "scrutiny": True}))

    def test_host_id_explicito(self):
        self.poner(host="otro")
        self.assertEqual(len(servidor.scrutiny_de({"id": "dl380", "scrutiny": "otro"})["discos"]), 1)

    def test_disco_sano_sin_alertas(self):
        self.poner()
        self.assertEqual(self.alertas(), [])

    def test_fallo_smart_es_critico(self):
        self.poner(estado=1)
        self.assertEqual(self.alertas(), [alerta("critico", "Disco cciss,0 (Lexar 512GB SSD): SMART indica fallo")])

    def test_temperatura(self):
        for t, nivel in ((59, None), (60, "aviso"), (70, "critico")):
            with self.subTest(temp=t):
                self.poner(temp=t)
                self.assertEqual(self.alertas(), [alerta(nivel, f"Disco cciss,0 (Lexar 512GB SSD) a {t} °C")] if nivel else [])

    def test_lectura_vieja(self):
        self.poner()
        self.assertEqual(self.alertas(ahora=1000 + 4 * 3600), [alerta("aviso", "Scrutiny: sin lecturas SMART desde hace 4 h")])

    def test_error_y_host_sin_discos(self):
        servidor.scrutiny = {"ts": 1, "error": "timed out"}
        self.assertEqual(self.alertas(), [alerta("aviso", "Scrutiny: timed out")])
        self.poner(host="otro")
        self.assertEqual(self.alertas(), [alerta("aviso", "Scrutiny: sin discos para este equipo")])

    def test_apagado_no_alerta(self):
        servidor.scrutiny = {"ts": 1, "error": "timed out"}
        with patch.object(servidor, "ilo", {}), patch.object(servidor.time, "time", return_value=1000):
            self.assertEqual(servidor.alertas_de({"id": "dl380", "agente": True, "scrutiny": True}, None, None, None),
                             [alerta("aviso", "Agente sin instalar")])
