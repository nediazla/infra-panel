"""Pruebas de la recogida opcional NVIDIA, sin hardware ni red."""
import importlib.util
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("infra_agente", Path(__file__).with_name("infra-agente.py"))
agente = importlib.util.module_from_spec(spec)
spec.loader.exec_module(agente)


class GpuTests(unittest.TestCase):
    def test_sin_nvidia(self):
        with patch.object(agente.shutil, "which", return_value=None), patch.object(agente.subprocess, "run") as run:
            self.assertIsNone(agente.gpus())
            run.assert_not_called()

    def test_varias_gpu_y_timeout(self):
        salida = 'NVIDIA RTX 3060, 0, 100, 12288, 45, 25.50, 170\n"GPU, segunda", 99, 200, 1000, 70, 80, 100\n'
        with patch.object(agente.shutil, "which", return_value="/usr/bin/nvidia-smi"), patch.object(agente.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, salida)) as run:
            gpus = agente.gpus()
            self.assertEqual(len(gpus), 2)
            self.assertEqual(gpus[0], dict(nombre="NVIDIA RTX 3060", util=0, vram_usada=100, vram_total=12288, temp=45, watts=25.5, limite_w=170))
            self.assertEqual(gpus[1]["nombre"], "GPU, segunda")
            self.assertEqual(run.call_args.kwargs["timeout"], 5)
            self.assertTrue(run.call_args.kwargs["check"])
            self.assertEqual(run.call_args.args[0][1:], ["--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,power.limit", "--format=csv,noheader,nounits"])

    def test_fallos_no_rompen_reporte(self):
        with patch.object(agente.shutil, "which", return_value="nvidia-smi"):
            for error in (OSError(), subprocess.TimeoutExpired("nvidia-smi", 5), subprocess.CalledProcessError(1, "nvidia-smi")):
                with patch.object(agente.subprocess, "run", side_effect=error):
                    self.assertIsNone(agente.gpus())
            for salida in ("", "salida rota", "GPU, N/A, 1, 2, 3, 4, 5", "GPU, NaN, 1, 2, 3, 4, 5"):
                with patch.object(agente.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, salida)):
                    self.assertIsNone(agente.gpus())


class GpuAmdTests(unittest.TestCase):
    def test_amd_sysfs(self):
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            d = Path(t) / "card1/device"
            (d / "hwmon/hwmon3").mkdir(parents=True)
            for f, v in {"vendor": "0x1002\n", "gpu_busy_percent": "12\n", "mem_info_vram_used": str(1024 * 1048576),
                         "mem_info_vram_total": str(8192 * 1048576), "uevent": "DRIVER=amdgpu\n",
                         "hwmon/hwmon3/temp1_input": "32000\n", "hwmon/hwmon3/power1_input": "25000000\n",
                         "hwmon/hwmon3/power1_cap": "103000000\n"}.items():
                (d / f).write_text(v)
            with patch.object(agente.glob, "glob", side_effect=lambda p: [str(d)] if p.endswith("card[0-9]/device") else sorted(map(str, d.glob("hwmon/hwmon*")))):
                g = agente.gpus_amd()
        self.assertEqual(g, [dict(nombre="AMD Radeon", util=12.0, vram_usada=1024.0, vram_total=8192.0, temp=32.0, watts=25.0, limite_w=103.0)])


if __name__ == "__main__":
    unittest.main()
