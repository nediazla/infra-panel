import unittest, importlib.util, pathlib
spec = importlib.util.spec_from_file_location("expuesto", pathlib.Path(__file__).with_name("expuesto.py"))
E = importlib.util.module_from_spec(spec); spec.loader.exec_module(E)

SS = "tcp *:443\ntcp *:80\ntcp 0.0.0.0:22\ntcp [::]:22\nudp *:443\nudp 0.0.0.0:51820\ntcp 127.0.0.1:2019\n"
UFW = """Status: active
To                         Action      From
51820/udp                  ALLOW       Anywhere
80/tcp                     ALLOW       Anywhere
443/tcp                    ALLOW       Anywhere
22/tcp on wg0              ALLOW       Anywhere
51820/udp (v6)             ALLOW       Anywhere (v6)
"""
CADDY = """{
	email admin@example.com
}
nass.example.com {
	root * /var/www/ig
	file_server
	reverse_proxy 192.168.1.172:8088
}
vault.example.com {
	@admin path /admin*
	respond @admin 403
	reverse_proxy 192.168.1.232:8093 {
		header_up X-Real-IP {remote_host}
	}
}
nuevo.example.com {
	reverse_proxy 10.0.0.9:3000
}
"""

class T(unittest.TestCase):
    def test_ss_solo_todas_las_interfaces(self):
        self.assertEqual(E.parse_ss(SS), {("tcp", 443), ("tcp", 80), ("tcp", 22), ("udp", 443), ("udp", 51820)})
    def test_ufw_separa_abiertos_y_por_interfaz(self):
        ab, li = E.parse_ufw(UFW)
        self.assertIn(("tcp", 443), ab); self.assertIn(("udp", 51820), ab)
        self.assertNotIn(("tcp", 22), ab); self.assertIn(("tcp", 22), li)
    def test_caddy(self):
        c = E.parse_caddy(CADDY)
        self.assertEqual(set(c), {"nass.example.com", "vault.example.com", "nuevo.example.com"})
        self.assertEqual(c["vault.example.com"]["destinos"], ["192.168.1.232:8093"]); self.assertTrue(c["vault.example.com"]["bloquea_admin"])
        self.assertTrue(c["nass.example.com"]["estatico"])
    def test_construir_marca_sin_catalogar_y_no_expone_ssh(self):
        d = E.construir(SS, UFW, CADDY, 4, {"192.168.1.232": "vault"}, ahora=1)
        ids = [e["id"] for e in d["entradas"]]
        self.assertNotIn("tcp-22", ids); self.assertIn("udp-51820", ids)
        self.assertEqual(sorted(d["sin_catalogar"]), ["nass.example.com", "nuevo.example.com", "vault.example.com"])  # ninguno está en el catálogo real
        self.assertEqual([c["nombre"] for c in d["cerrados"]], ["22/tcp"])
        v = next(e for e in d["entradas"] if e["id"] == "vault.example.com")
        self.assertIn("vault (192.168.1.232:8093)", v["destino"]); self.assertIn("/admin bloqueado", v["notas"])
        self.assertEqual(next(e for e in d["entradas"] if e["id"] == "nuevo.example.com")["riesgo"], "revisar")
if __name__ == "__main__": unittest.main()
