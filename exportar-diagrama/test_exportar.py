import importlib.util
import json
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
        nodos = [{'id': str(i), 'nombre': str(i), 'padre': '0' if i else None} for i in range(5)]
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


if __name__ == '__main__':
    unittest.main()
