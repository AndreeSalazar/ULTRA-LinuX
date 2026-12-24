#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Fixture-only verification of the local import and publication gate."""
import argparse
from pathlib import Path
import subprocess
import tempfile
import runpy
import unittest
from unittest.mock import patch

BASE=Path(__file__).resolve().parent
importer=runpy.run_path(str(BASE/'importar-super-grafo.py'))
g=importer['imported'].__globals__
release=runpy.run_path(str(BASE/'ultra-release.py'))
rg=release['command_prepare'].__globals__

class Import(unittest.TestCase):
    def test_reproducible_local_snapshot_preserves_previous(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'ultra'; source=Path(tmp)/'super-grafo'
            root.mkdir();source.mkdir(); apps=root/'src/apps';apps.mkdir(parents=True)
            (apps/'anterior.txt').write_text('anterior')
            def git(*args):
                subprocess.run(['git','-C',str(source),*args],check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            git('init');git('config','user.name','Fixture');git('config','user.email','fixture@example.invalid')
            for name in ('ultra-carpetas/Cargo.toml','carpetas-nucleo/Cargo.toml','python/super_neuronal/encoder.py','Museo/catalogo.json','docs/museo-ub.json','COPYING','no-importar.txt'):
                p=source/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_text(name)
            git('add','.');git('commit','-m','fixture')
            with patch.dict(g,ROOT=root,APPS=apps):
                importer['imported'](source)
                record=importer['verify']()
                self.assertTrue(record['local_only'])
                self.assertEqual(len(record['files']),6)
                self.assertFalse((apps/'no-importar.txt').exists())
                backup=next((root/'build').glob('sg-anterior-*'))
                self.assertEqual((backup/'anterior.txt').read_text(),'anterior')
                (apps/'COPYING').write_text('modified')
                with self.assertRaises(ValueError):importer['verify']()

    def test_local_release_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); key=root/'fixture.key';key.write_text('not a key')
            args=argparse.Namespace(artifacts=root/'pc',output=root/'out',signing_key=key,profile='pc',version='v1.0.0',channel='stable')
            with patch.dict(rg,sums_for=lambda *args:None,parse_json=lambda *args:{'local_only':True}):
                with self.assertRaises(release["ReleaseError"]) as error:
                    release['command_prepare'](args)
                self.assertIn('privadas',str(error.exception))

if __name__=='__main__':unittest.main()
