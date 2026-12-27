#!/usr/bin/env python3
"""Change-only config writes and consumer reloads; no actual desktop actions."""
import os
import runpy
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[1]
SOURCE=Path(sys.argv.pop(1)) if len(sys.argv)>1 else ROOT/'src/rootfs/bin/ultra-personalizar'
ETC=Path(sys.argv.pop(1)) if len(sys.argv)>1 else ROOT/'src/rootfs/desktop'

@unittest.skipUnless(os.name=='posix','requires real Linux file identity and permissions')
class WriteOnlyOnChange(unittest.TestCase):
    def setUp(self):
        d=tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root=Path(d.name).resolve()
        self.ns=runpy.run_path(str(SOURCE))['escribir'].__globals__
        self.ns['TEMA']=self.root/'theme'
        self.ns['ETC']=ETC
        self.ns['ESTADO']=self.root/'personal.json'
        self.events=[]
        for name in ('cursor_gtk','terminal_acento','aplicar_hyprland','poner_fondo','ejecutar','lanzar'):
            self.ns[name]=lambda *args,n=name:self.events.append((n,*args))
        self.estado=self.ns['DEFECTO'].copy()

    def test_equal_bytes_keep_inode_mtime(self):
        p=self.root/'settings'
        self.assertTrue(self.ns['escribir'](p,'hola\n'))
        before=p.stat()
        self.assertFalse(self.ns['escribir'](p,'hola\n'))
        after=p.stat()
        self.assertEqual((before.st_ino,before.st_mtime_ns),(after.st_ino,after.st_mtime_ns))
        self.assertTrue(self.ns['escribir'](p,'nuevo\n'))
        self.assertEqual(p.read_text(),'nuevo\n')
        self.assertNotEqual(p.stat().st_ino,before.st_ino)

    def test_symlink_is_not_followed(self):
        target=self.root/'original';target.write_text('conservar')
        link=self.root/'link';link.symlink_to(target)
        with self.assertRaises(OSError):self.ns['escribir'](link,'modificar')
        self.assertEqual(target.read_text(),'conservar')

    def test_default_persisted_once(self):
        self.ns['guardar'](self.estado)
        p=self.ns['ESTADO'];before=p.stat()
        self.ns['guardar'](self.estado)
        self.assertEqual((p.stat().st_ino,p.stat().st_mtime_ns),(before.st_ino,before.st_mtime_ns))

    def test_generation_identical_and_reload_only_affected(self):
        with patch.dict(os.environ,{'WAYLAND_DISPLAY':'fixture'}):
            self.ns['aplicar'](self.estado)
            paths={p.relative_to(self.ns['TEMA']).as_posix():(p.stat().st_ino,p.stat().st_mtime_ns)
                   for p in self.ns['TEMA'].rglob('*') if p.is_file()}
            self.assertGreaterEqual(len(paths),4)
            self.events.clear()
            self.ns['aplicar'](self.estado,anterior=self.estado.copy())
            self.assertEqual(self.events,[])
            self.assertEqual(paths,{p.relative_to(self.ns['TEMA']).as_posix():(p.stat().st_ino,p.stat().st_mtime_ns)
                                   for p in self.ns['TEMA'].rglob('*') if p.is_file()})
            clock=dict(self.estado,reloj='12h')
            self.ns['aplicar'](clock,anterior=self.estado)
            self.assertEqual([e[1] for e in self.events],['pkill','waybar'])
            self.events.clear()
            avisos=dict(clock,avisos='abajo-derecha')
            self.ns['aplicar'](avisos,anterior=clock)
            self.assertEqual([e[1] for e in self.events],['pkill','mako'])
            self.events.clear()
            cursor=dict(avisos,cursor='48')
            self.ns['aplicar'](cursor,anterior=avisos)
            self.assertEqual([e[0] for e in self.events],['cursor_gtk','aplicar_hyprland'])
            self.events.clear()
            self.ns['aplicar'](cursor)
            self.assertIn('poner_fondo',[e[0] for e in self.events])

if __name__=='__main__':
    unittest.main()
