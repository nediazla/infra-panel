import importlib.util
import json
import re
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

spec = importlib.util.spec_from_file_location('exportar', Path(__file__).with_name('exportar.py'))
e = importlib.util.module_from_spec(spec)
spec.loader.exec_module(e)
EJEMPLOS = Path(__file__).resolve().parents[1] / 'datos-ejemplo'


class ExportarTests(unittest.TestCase):
    def test_ejemplo_svg_y_redaccion(self):
        topo = json.loads((EJEMPLOS/'topologia.json').read_text())
        redes = json.loads((EJEMPLOS/'redes.json').read_text())
        for ocultar in (False, True):
            with self.subTest(redactar=ocultar), tempfile.TemporaryDirectory() as carpeta, patch.object(e.shutil, 'which', return_value=None):
                n, errores, png = e.exportar(topo, redes, carpeta, ocultar, True)
                self.assertEqual(n, len(topo['nodos']))
                self.assertEqual(errores, [])
                self.assertFalse(png)
                svg = Path(carpeta, 'diagrama.svg').read_text()
                ET.fromstring(svg)
                if ocultar:
                    self.assertNotIn('nd2tech.com', svg)
                    self.assertNotRegex(svg, r'(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}')

    def test_v2_dimensiones_anidacion_y_privacidad(self):
        topo = json.loads((EJEMPLOS/'topologia.json').read_text())
        redes = json.loads((EJEMPLOS/'redes.json').read_text())
        for vista in ('completa', 'compacta'):
            root, cajas, textos, _ = e.generar(topo, redes, True, vista)
            self.assertLessEqual(int(root.get('width')), 2400)
            self.assertLessEqual(int(root.get('height')), 3000)
            self.assertEqual(e.comprobar(cajas, textos), [])
            svg = ET.tostring(root).decode()
            self.assertNotRegex(svg, r'(?:\d{1,3}\.){3}\d{1,3}')
            self.assertNotIn('snmp', svg.lower())
            if vista == 'completa':
                self.assertIn('web', cajas.padres)
                self.assertIn('lpic1-deb', cajas.padres)
            else:
                self.assertIn('contenedores', svg)
                self.assertNotIn('lpic1-deb', svg)

    def test_cables_no_atraviesan_tarjetas(self):
        topo = json.loads((EJEMPLOS/'topologia.json').read_text())
        root, cajas, _, _ = e.generar(topo)
        nodos = {n['id'] for n in topo['nodos']}
        for path in root.findall(f'{{{e.NS}}}path'):
            ordenes = re.findall(r'([MLHV])\s*([\d.]+)(?:\s+([\d.]+))?', path.get('d'))
            x = y = 0
            for cmd, a, b in ordenes:
                nx, ny = (float(a), float(b)) if cmd in ('M','L') else (float(a),y) if cmd == 'H' else (x,float(a))
                if cmd != 'M':
                    for nombre, cx, cy, w, h in cajas:
                        if nombre not in nodos:
                            continue
                        if x == nx:
                            self.assertFalse(cx < x < cx+w and max(min(y,ny),cy) < min(max(y,ny),cy+h), nombre)
                        else:
                            self.assertFalse(cy < y < cy+h and max(min(x,nx),cx) < min(max(x,nx),cx+w), nombre)
                x,y = nx,ny

    def test_sin_ips_texto_libre_ipv6(self):
        topo = {'nodos': [{'id':'a','nombre':'192.168.2.2 / fd12::123 / ::1', 'ip':'2001:db8::10'}]}
        root, _, _, _ = e.generar(topo, [{'nombre':'10.1.2.0/24','uso':'Ruta 172.16.1.1 y fe80::1'}], True)
        svg = ET.tostring(root).decode()
        for ip in ('192.168.2.2','fd12::123','::1','2001:db8::10','10.1.2.0','172.16.1.1','fe80::1'):
            self.assertNotIn(ip, svg)

    def test_anidacion_explicita_y_fuera(self):
        cajas = e.Cajas()
        cajas.extend([('host', 0, 0, 300, 300), ('a', 10, 10, 50, 50)])
        self.assertTrue(e.comprobar(cajas, []))
        cajas.padres['a'] = 'host'
        self.assertFalse(e.comprobar(cajas, []))
        cajas.append(('b', 20, 20, 50, 50))
        cajas.padres['b'] = 'host'
        self.assertTrue(e.comprobar(cajas, []))
        cajas[1] = ('a', -10, 10, 50, 50)
        self.assertIn('Caja fuera de contenedor: a', e.comprobar(cajas, []))

    def test_credencial_no_consultada(self):
        class Nodo(dict):
            def __getitem__(self, clave):
                if clave == 'snmp':
                    raise AssertionError('Credencial consultada')
                return super().__getitem__(clave)
        topo = {'nodos': [Nodo(id='a', nombre='a', snmp='CENTINELA') ]}
        for ocultar in (False, True):
            with tempfile.TemporaryDirectory() as carpeta, patch.object(e.shutil, 'which', return_value=None):
                e.exportar(topo, [], carpeta, ocultar, True, True)
                self.assertNotIn('CENTINELA', Path(carpeta, 'diagrama.svg').read_text())

    def test_redaccion_recursiva(self):
        dato = {'nombre': 'vault.nd2tech.com 8.8.8.8 192.168.1.2 aa:bb:cc:dd:ee:ff',
                'ssh': 'secreto ficticio', 'web': 'https://usuario:secreto@example.test',
                'ssid': 'privado', 'serial': 'ABC', 'ip': '2606:4700:4700::1111'}
        salida = json.dumps(e.redactar(dato))
        for valor in ('nd2tech.com', '8.8.8.8', 'aa:bb:', 'secreto', 'privado', 'ABC', '2606:'):
            self.assertNotIn(valor, salida)
        self.assertIn('192.168.1.2', salida)
        self.assertIn('example.com', salida)

    def test_velocidades_en_svg(self):
        nodos = [{'id': str(i), 'nombre': str(i), 'tipo': 'switch', 'padre': '0' if i else None} for i in range(5)]
        enlaces = [{'a': '0', 'b': str(i), 'velocidad_mbps': v, 'punteado': i == 1}
                   for i, v in enumerate((100, 1000, 2500, 10000), 1)]
        root, _, _, _ = e.generar({'nodos': nodos, 'enlaces': enlaces})
        paths = root.findall(f'{{{e.NS}}}path')
        self.assertEqual([float(p.get('stroke-width')) for p in paths], [1.5, 2.5, 4, 6])
        self.assertEqual(paths[0].get('stroke-dasharray'), '5 5')
        self.assertEqual(e.velocidad({})[0], 1)
        self.assertEqual(len({p.get('stroke') for p in paths}), 4)

    def test_detector_rechaza_solapes_y_textos_fuera(self):
        caja = ('a', 0, 0, 100, 100)
        self.assertTrue(e.comprobar([caja, ('b', 50, 50, 100, 100)], []))
        self.assertTrue(e.comprobar([caja], [('texto', 90, 20, 50, 16, caja)]))
        self.assertFalse(e.comprobar([caja, ('b', 100, 0, 100, 100)], []))

    def test_ciclos_y_padres_invalidos(self):
        for nodos in ([{'id': 'a', 'padre': 'a'}], [{'id': 'a', 'padre': 'b'}], [{'id': 'a'}, {'id': 'a'}]):
            with self.assertRaises(ValueError):
                e.generar({'nodos': nodos})

    def test_texto_largo_y_xml(self):
        root, cajas, textos, _ = e.generar({'nodos': [{'id': 'a', 'nombre': '<&>'*100, 'so': 'W'*500}]}, [])
        self.assertFalse(e.comprobar(cajas, textos))
        ET.fromstring(ET.tostring(root))

    def test_sin_ips_quita_fragmentos_de_ip_pero_no_versiones(self):
        casos = {
            "ESP32 .156": "ESP32",
            "Equipos de casa, Proxmox (.235), LXC de servicios, Cisco 3650 (.3) y 2901 (.2, WAN)": "Equipos de casa, Proxmox, LXC de servicios, Cisco 3650 y 2901",
            "Cisco 2901 (.100-.199)": "Cisco 2901",
            "VM 210 .10, VM 211 .20": "VM 210, VM 211",
            "Hub: casa (.2), móvil (.11), tablet (.13)": "Hub: casa, móvil, tablet",
            "IOS XE 16.12.14": "IOS XE 16.12.14", "Proxmox VE 9.2": "Proxmox VE 9.2", "File Browser v2.63.23": "File Browser v2.63.23",
            "Debian 13": "Debian 13", "IOS 15.7(3)M8": "IOS 15.7(3)M8",
        }
        for entrada, esperado in casos.items():
            self.assertEqual(e.sin_direcciones(entrada), esperado, entrada)
        self.assertEqual(e.sin_direcciones("gw 192.168.1.1 (.1)"), "gw [IP oculta]")

    def test_sin_ips_no_deja_octetos_sueltos_en_el_svg(self):
        with tempfile.TemporaryDirectory() as carpeta:
            e.exportar(json.loads((EJEMPLOS / 'topologia.json').read_text()), json.loads((EJEMPLOS / 'redes.json').read_text()),
                       carpeta, ocultar=True, sin_ips=True)
            svg = (Path(carpeta) / 'diagrama.svg').read_text()
        self.assertIsNone(re.search(r'(?<![\w.])\.\d{1,3}\b', svg), "queda un octeto suelto tipo .156")
        self.assertIsNone(re.search(r'\((?:\s*\.\d)', svg), "queda un paréntesis con octetos tipo (.235)")

    def test_ningun_cable_atraviesa_una_tarjeta(self):
        root, cajas, _, _ = e.generar(json.loads((EJEMPLOS / 'topologia.json').read_text()), json.loads((EJEMPLOS / 'redes.json').read_text()))
        tarjetas = [c for c in cajas if not str(c[0]).startswith('enlace-')]
        n_cables = 0
        for path in root.iter('{http://www.w3.org/2000/svg}path'):
            toks = re.findall(r'[MHV]|-?\d+(?:\.\d+)?', path.get('d'))
            x = y = 0.0; i = 0; n_cables += 1
            while i < len(toks):
                c = toks[i]; i += 1
                if c == 'M': x, y = float(toks[i]), float(toks[i+1]); i += 2; continue
                if c == 'H': nx, ny = float(toks[i]), y
                else: nx, ny = x, float(toks[i])
                i += 1
                lo_x, hi_x, lo_y, hi_y = min(x, nx), max(x, nx), min(y, ny), max(y, ny)
                for ident, bx, by, bw, bh in tarjetas:   # el interior es estricto: tocar el borde (por donde entra el cable) es válido
                    self.assertFalse(lo_x < bx+bw and hi_x > bx and lo_y < by+bh and hi_y > by,
                                     f'un cable ({x},{y})→({nx},{ny}) atraviesa la tarjeta {ident}')
                x, y = nx, ny
        self.assertGreater(n_cables, 5)

    def test_varios_cables_al_mismo_servidor_se_funden_en_una_etiqueta(self):
        topo = json.loads((EJEMPLOS / 'topologia.json').read_text())
        dobles = [(a['a'], a['b']) for a in topo['enlaces'] for b in topo['enlaces'] if a is not b and (a['a'], a['b']) == (b['a'], b['b'])]
        self.assertTrue(dobles, 'los datos de ejemplo deben tener dos cables entre el mismo par (dl380 ↔ cisco-3650)')
        root, _, textos, _ = e.generar(topo, json.loads((EJEMPLOS / 'redes.json').read_text()))
        self.assertIn('2×1G', [t[0] for t in textos])

    def test_los_cables_casi_no_se_cruzan_entre_si(self):
        """Métrica de legibilidad: cruces propios (perpendiculares, estrictos) entre cables distintos. La v2 anterior tenía 22; esta, 3."""
        root, _, _, _ = e.generar(json.loads((EJEMPLOS / 'topologia.json').read_text()), json.loads((EJEMPLOS / 'redes.json').read_text()))
        caminos = []
        for path in root.iter('{http://www.w3.org/2000/svg}path'):
            toks = re.findall(r'[MHV]|-?\d+(?:\.\d+)?', path.get('d')); x = y = 0.0; i = 0; segs = []
            while i < len(toks):
                c = toks[i]; i += 1
                if c == 'M': x, y = float(toks[i]), float(toks[i+1]); i += 2; continue
                nx, ny = (float(toks[i]), y) if c == 'H' else (x, float(toks[i])); i += 1
                segs.append((x, y, nx, ny)); x, y = nx, ny
            caminos.append(segs)
        cruces = 0
        for a in range(len(caminos)):
            for b in range(a + 1, len(caminos)):
                for x1, y1, x2, y2 in caminos[a]:
                    for u1, v1, u2, v2 in caminos[b]:
                        h1, h2 = y1 == y2, v1 == v2
                        if h1 == h2: continue   # paralelos o coincidentes (tronco común): no es un cruce
                        (hx1, hx2, hy), (vx, vy1, vy2) = ((min(x1, x2), max(x1, x2), y1), (u1, min(v1, v2), max(v1, v2))) if h1 \
                            else ((min(u1, u2), max(u1, u2), v1), (x1, min(y1, y2), max(y1, y2)))
                        cruces += hx1 < vx < hx2 and vy1 < hy < vy2
        self.assertLessEqual(cruces, 5, f'{cruces} cruces entre cables: el diagrama vuelve a enredarse')


if __name__ == '__main__':
    unittest.main()
