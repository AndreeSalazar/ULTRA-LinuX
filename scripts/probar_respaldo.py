#!/usr/bin/env python3
"""ultra-respaldo on a disposable home: selection, archive, rotation, restore."""
import importlib.machinery
import importlib.util
import os
import json
import sys
import types
from pathlib import Path
import shutil
import subprocess
import tempfile
import tarfile
import unittest
from unittest.mock import patch

SOURCE = Path(__file__).resolve().parents[1]/'src/rootfs/bin/ultra-respaldo'
loader = importlib.machinery.SourceFileLoader('ultra_respaldo', str(SOURCE))
spec = importlib.util.spec_from_loader(loader.name, loader)
app = importlib.util.module_from_spec(spec); # Windows only runs portable unit tests; the actual flock/fsync directory path is Linux.
if os.name == 'nt':
    sys.modules.setdefault('fcntl', types.ModuleType('fcntl'))
loader.exec_module(app)

TAR = shutil.which('tar')
if os.name == 'nt':
    git_bin = Path(r'C:\Program Files\Git\usr\bin')
    if (git_bin/'tar.exe').is_file():
        TAR = str(git_bin/'tar.exe')
        os.environ['PATH'] = str(git_bin) + os.pathsep + os.environ.get('PATH', '')
GNU = bool(TAR) and 'GNU tar' in subprocess.run([TAR, '--version'], capture_output=True, text=True).stdout


class Respaldo(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.home = Path(self.temp.name)/'home'
        files = {
            '.config/hypr/ajustes.conf': 'tema',
            '.config/BraveSoftware/Default/Cache/data_0': 'x'*100,
            '.config/BraveSoftware/Default/Bookmarks': '{}',
            '.local/share/keyrings/login.keyring': 'secreto',
            '.local/share/ultra/apps/heronite/Heronite.AppImage': 'binario',
            '.local/share/ultra/portapapeles/pin.json': '[]',
            '.local/share/heronite/config.json': '{}',
            '.local/share/heronite/images/arte.png': 'png',
            '.local/share/Steam/steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/Saved Games/CD Projekt Red/save.dat': 'partida',
            '.local/share/Steam/steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/AppData/Local/NVIDIA/DXCache/x.bin': 'cache',
            '.local/share/Steam/steamapps/common/Juego/enorme.pak': 'no',
            'Descargas/video.mkv': 'no',
            'Documentos/notas.txt': 'hola',
        }
        for rel, text in files.items():
            path = self.home/rel; path.parent.mkdir(parents=True, exist_ok=True); path.write_text(text)
        self.local = self.home/'.local/share/ultra/respaldos'
        self.patches = [patch.object(app, 'HOME', self.home), patch.object(app, 'LOCAL', self.local)]
        if GNU: self.patches.append(patch.object(app, 'TAR', TAR))
        for p in self.patches: p.start()

    def tearDown(self):
        for p in reversed(self.patches): p.stop()
        self.temp.cleanup()

    def selected(self):
        files, state = app.collect()
        return {p.relative_to(self.home).as_posix() for p in files}, state

    def test_selection_keeps_settings_and_saves_without_caches_or_games(self):
        chosen, _ = self.selected()
        for wanted in ('.config/hypr/ajustes.conf', '.config/BraveSoftware/Default/Bookmarks',
                       '.local/share/keyrings/login.keyring', '.local/share/ultra/portapapeles/pin.json',
                       '.local/share/heronite/config.json', 'Documentos/notas.txt',
                       '.local/share/Steam/steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/Saved Games/CD Projekt Red/save.dat'):
            self.assertIn(wanted, chosen)
        for unwanted in ('Cache/data_0', 'Heronite.AppImage', 'images/arte.png', 'DXCache', 'enorme.pak', 'video.mkv'):
            self.assertFalse(any(unwanted in c for c in chosen), unwanted)

    def test_size_limits_skip_large_files_and_budget(self):
        with patch.object(app, 'FILE_LIMIT', 3):
            chosen, state = self.selected()
        self.assertNotIn('.local/share/keyrings/login.keyring', chosen)
        self.assertGreater(state['omitidos'], 0)
        with patch.object(app, 'BUDGET', 0):
            chosen, state = self.selected()
        self.assertEqual(chosen, set())

    @unittest.skipUnless(GNU and os.name != 'nt', 'requiere GNU tar y flock Linux')
    def test_archive_rotation_and_restore_into_new_folder(self):
        stamps = iter(f'20261102-00000{i}' for i in range(9))
        with patch.object(app.time, 'strftime', lambda fmt: next(stamps)):
            for _ in range(3):
                final, manifest = app.create(self.local, keep=2)
            kept = app.backups(self.local)
            self.assertEqual([p.name for p in kept], [p.name for p in kept][-2:])
            self.assertEqual(len(kept), 2)
            self.assertEqual(len(list(self.local.glob('*.json'))), 2)
            self.assertEqual(list(self.local.glob('.parcial-*')), [])
            self.assertGreaterEqual(manifest['archivos'], 7)
            (self.home/'Documentos/notas.txt').write_text('cambiado')
            target = app.restore(final)
        self.assertEqual((target/'Documentos/notas.txt').read_text(), 'hola')
        self.assertEqual((self.home/'Documentos/notas.txt').read_text(), 'cambiado', 'live file untouched')
        self.assertTrue((target/'.local/share/keyrings/login.keyring').is_file())

    def fixture(self, data=b'archive'):
        self.local.mkdir(parents=True, exist_ok=True)
        archive = self.local/'ULTRA-respaldo-test.tar.gz'
        archive.write_bytes(data)
        manifest = {'version': 2, 'archivo': archive.name,
                    'bytes_comprimidos': len(data), 'sha256': app.sha256(archive)}
        archive.with_name(archive.name+'.json').write_text(json.dumps(manifest))
        return archive

    def test_integrity_rejects_same_size_corruption_before_extraction(self):
        archive = self.fixture()
        with patch.object(app, 'verify_tar') as check:
            self.assertIn('SHA-256', app.verify(archive))
            check.assert_called_once()
        archive.write_bytes(b'corrupt')
        with patch.object(app.subprocess, 'run') as extract:
            with self.assertRaisesRegex(ValueError, 'SHA-256'):
                app.restore(archive)
            extract.assert_not_called()
        self.assertFalse((self.home/'Restaurado').exists())

    def test_legacy_is_not_claimed_verified(self):
        archive = self.fixture()
        archive.with_name(archive.name+'.json').unlink()
        with patch.object(app, 'verify_tar'):
            with self.assertRaises(ValueError):
                app.verify(archive)
            self.assertIn('sin hash original', app.verify(archive, legacy=True))

    def test_failed_tar_never_rotates_old_backup(self):
        archive = self.fixture()
        with patch.object(app, 'compressor', return_value=('--gzip', '.tar.gz')), \
             patch.object(app.shutil, 'disk_usage', return_value=shutil._ntuple_diskusage(2**40, 0, 2**40)), \
             patch.object(app.subprocess, 'run', return_value=subprocess.CompletedProcess([], 1, '', 'changed')):
            with self.assertRaisesRegex(ValueError, 'no completo'):
                app.create_locked(self.local, 1)
        self.assertEqual(app.backups(self.local), [archive])
        self.assertEqual(list(self.local.glob('.parcial-*')), [])

    @unittest.skipUnless(GNU, 'requiere GNU tar')
    def test_real_tar_and_manifest(self):
        archive = self.fixture()
        with tarfile.open(archive, 'w:gz') as tar:
            tar.add(self.home/'Documentos/notas.txt', arcname='Documentos/notas.txt')
        sidecar = archive.with_name(archive.name+'.json')
        sidecar.write_text(json.dumps({'version': 2, 'archivo': archive.name,
            'bytes_comprimidos': archive.stat().st_size, 'sha256': app.sha256(archive)}))
        self.assertTrue(app.has_current_manifest(archive))
        self.assertIn('SHA-256', app.verify(archive))
        sidecar.unlink()
        self.assertFalse(app.has_current_manifest(archive))

    def test_wrong_manifest_cannot_pass(self):
        archive = self.fixture()
        sidecar = archive.with_name(archive.name+'.json')
        manifest = json.loads(sidecar.read_text())
        manifest['archivo'] = 'another.tar.gz'
        sidecar.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, 'no corresponde'):
            app.verify(archive)

    def test_restore_rejects_foreign_files(self):
        other = self.home/'otro.tar.gz'; other.write_text('x')
        with self.assertRaises(ValueError): app.restore(other)

    @unittest.skipUnless(GNU and os.name != 'nt', 'requiere GNU tar y flock Linux')
    def test_personal_rotates_only_after_success(self):
        stamps = iter(('20261102-000000', '20261102-000001', '20261102-000002'))
        with patch.object(app.time, 'strftime', side_effect=stamps):
            first, _ = app.create(self.local, app.KEEP_PERSONAL)
            with patch.object(app.subprocess, 'run', return_value=subprocess.CompletedProcess([], 2, '', 'fallo')):
                with self.assertRaises(ValueError):
                    app.create(self.local, app.KEEP_PERSONAL)
            self.assertEqual(app.backups(self.local), [first])
            newest, _ = app.create(self.local, app.KEEP_PERSONAL)
        self.assertEqual(app.backups(self.local), [first, newest])
        self.assertEqual(len(list(self.local.glob('*.json'))), 2)


if __name__ == '__main__': unittest.main(verbosity=2)
