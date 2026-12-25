#!/usr/bin/env python3
"""Portable fixtures: no /proc access, cgroups or killed processes."""
import runpy
import tempfile
import unittest
from pathlib import Path

BIN = Path(__file__).resolve().parents[1] / 'src/rootfs/bin'
report = runpy.run_path(str(BIN/'ultra-oom'))['report']
check = runpy.run_path(str(BIN/'ultra-salud'))['check_memory']


class Oom(unittest.TestCase):
    def test_high_without_oom(self):
        result = check('[LIMITES DE RECURSOS]\nmemory.events: low 0\nhigh 39102\nmax 0\noom 0\noom_kill 0\n')
        self.assertEqual(result[0], 'AMARILLO')
        self.assertIn('39102', result[2])

    def test_hard_limit_without_kill(self):
        self.assertEqual(check('[LIMITES]\nmax 4\noom 1\noom_kill 0\n')[0], 'AMARILLO')

    def test_real_oom_not_confused_with_ram_total(self):
        self.assertEqual(check('[LIMITES]\noom_kill 2\n')[0], 'ROJO')

    def test_missing_data_not_green(self):
        self.assertEqual(check('[OTRO]\noom_kill 0\n')[0], 'AMARILLO')
        self.assertEqual(check('[LIMITES]\noom_kill 0\n')[0], 'VERDE')

    def test_scopes_and_unavailable_counters(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            proc, cg = root/'proc', root/'cg'
            proc.mkdir(); cg.mkdir()
            (proc/'vmstat').write_text('oom_kill 2\ncompact_stall 12\n')
            (cg/'memory.events').write_text('high 39102\noom_kill 0\n')
            (cg/'memory.events.local').write_text('high 9\noom_kill 0\n')
            (cg/'memory.high').write_text('max\n')
            (cg/'memory.stat').write_text('anon 1234\nfile 4567\nworkingset_refault_file 8\n')
            (cg/'memory.swap.current').write_text('0\n')
            (proc/'meminfo').write_text('MemTotal: 16384000 kB\nMemAvailable: 1048576 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n')
            (cg/'memory.max').write_text('14607536128\n')
            (proc/'pressure').mkdir()
            (proc/'pressure'/'memory').write_text('some avg10=0.00 avg60=0.00 avg300=0.00 total=42\n')
            output = report(proc, cg)
            self.assertIn('global_vm oom_kill=2', output)
            self.assertIn('eventos_jerarquicos high=39102', output)
            self.assertIn('eventos_locales high=9', output)
            self.assertIn('memory.high=max', output)
            self.assertIn('memory.swap.current=0', output)
            self.assertIn('anon=1234 file=4567 kernel=NA', output)
            self.assertIn('workingset_refault_file=8', output)
            self.assertIn('MemAvailable=1048576 SwapTotal=0 SwapFree=0', output)
            self.assertIn('PSI global memory: some', output)
            self.assertIn('PSI sesion io: NA', output)
            self.assertIn('oom_group_kill=NA', output)


if __name__ == '__main__':
    unittest.main()
