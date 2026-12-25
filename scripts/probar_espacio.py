#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Contabilidad y límites de la limpieza de registros."""
import os
from pathlib import Path
import runpy
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch


app = runpy.run_path(str(Path(__file__).resolve().parents[1] / 'src/rootfs/bin/ultra-espacio'))
globals_app = app['log_candidates'].__globals__


class Almacenamiento(unittest.TestCase):
    def test_used_available_and_reserved_blocks(self):
        sample = SimpleNamespace(f_blocks=100, f_bfree=40, f_bavail=30, f_frsize=2**30)
        with patch.object(os, 'statvfs', return_value=sample), \
             patch.object(app['subprocess'], 'run', return_value=SimpleNamespace(stdout='/juegos /dev/sda3 ext4')):
            report = app['describe']('Juegos', Path('/juegos'))
        self.assertIn('60.00 GiB usados', report)
        self.assertIn('30.00 GiB disponibles', report)
        self.assertIn('100.00 GiB en total', report)
        self.assertIn('10.00 GiB de reserva', report)

    def test_watcher_replaces_process_with_native_binary(self):
        native = '/usr/local/bin/ultra-espacio-vigilar'
        with patch.object(os, 'geteuid', return_value=1000, create=True), \
             patch.object(app['sys'], 'argv', ['ultra-espacio', 'vigilar']), \
             patch.object(os.path, 'isfile', return_value=True), \
             patch.object(os, 'access', return_value=True), \
             patch.object(os, 'execv', side_effect=RuntimeError('exec sentinel')) as execute:
            with self.assertRaisesRegex(RuntimeError, 'exec sentinel'):
                app['main']()
        execute.assert_called_once_with(native, [native])

    def test_watcher_fallback_preserves_low_space_episodes(self):
        limit = 4 * 1024**3
        alert = 'Quedan menos de 4 GiB en la carpeta de usuario. Revisa Almacenamiento con Super+F7.'
        samples = iter([limit - 1, 0, limit, limit - 1])
        alerts = []
        with patch.object(os, 'geteuid', return_value=1000, create=True), \
             patch.object(app['sys'], 'argv', ['ultra-espacio', 'vigilar']), \
             patch.object(os.path, 'isfile', return_value=False), \
             patch.dict(globals_app, available=lambda: next(samples), notify=alerts.append), \
             patch.object(time, 'sleep', return_value=None):
            with self.assertRaises(StopIteration):
                app['main']()
        self.assertEqual(alerts, [alert, alert])

    def test_only_confirmed_and_still_closed_log_is_removed(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            cache = home / '.cache/ultra'
            cache.mkdir(parents=True)
            old = time.time() - 8 * 86400
            for name in ('steam.log', 'brave.log', 'notas.txt'):
                path = cache / name
                path.write_bytes(b'x' * (1024**2 + 1))
                os.utime(path, (old, old))
            (cache / 'heroic.log').symlink_to(cache / 'notas.txt')
            with patch.dict(globals_app, HOME=home, opened=lambda: set()):
                planned = app['log_candidates']()
            self.assertEqual({path.name for path in planned}, {'steam.log', 'brave.log'})
            busy = str(cache / 'brave.log')
            with patch.dict(globals_app, HOME=home, opened=lambda: {busy}):
                self.assertGreater(app['clean'](planned), 0)
            self.assertFalse((cache / 'steam.log').exists())
            for name in ('brave.log', 'notas.txt', 'heroic.log'):
                self.assertTrue((cache / name).exists())


if __name__ == '__main__':
    unittest.main(verbosity=2)
