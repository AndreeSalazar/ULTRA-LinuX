#!/usr/bin/env python3
"""Regression tests for native window organization and on-demand notifications."""
import json, os, runpy, tempfile, unittest
from pathlib import Path
from unittest.mock import patch, Mock
ROOT=Path(__file__).resolve().parents[1]
DESKTOP=ROOT/'src/rootfs/desktop'
app=runpy.run_path(str(ROOT/'src/rootfs/bin/ultra-super'))
g=app['avisos_vista'].__globals__

class Ergonomia(unittest.TestCase):
    def test_native_actions_and_no_binding_loss(self):
        lua=(DESKTOP/'hyprland.lua').read_text(encoding='utf-8')
        self.assertIn('hl.bind("SUPER + SHIFT + " .. direction, hl.dsp.window.move({ direction = direction, group_aware = false }))',lua)
        for key in ('SUPER + F12','SUPER + KP_5','SUPER + KP_Begin','SUPER + ALT + F11','SUPER + CTRL + N','SUPER + CTRL + Y','SUPER + V','SUPER + F11'):
            self.assertEqual(lua.count('hl.bind("'+key+'",'),1,key)
        self.assertIn('hl.bind("SUPER + CTRL + N", hl.dsp.exec_cmd("ultra-super avisos"))',lua)
    def test_static_bar_and_menu_routes(self):
        hud=json.loads((DESKTOP/'waybar.jsonc').read_text(encoding='utf-8'))[0]
        avisos=hud['custom/avisos']
        self.assertIn('custom/avisos',hud['modules-right'])
        self.assertNotIn('exec',avisos);self.assertNotIn('interval',avisos)
        self.assertEqual(avisos['on-click'],'ultra-super avisos')
        self.assertEqual(avisos['on-click-right'],'makoctl restore')
        self.assertLessEqual(hud['hyprland/window']['max-length'],12)
        self.assertEqual([x[3] for x in app['MENUS']['avisos'][2]],
          [['ultra-super','avisos-lista'],['ultra-super','avisos-historial'],['makoctl','restore'],['makoctl','dismiss','-a']])
    def test_notifications_view_reads_fixed_local_command_only(self):
        with patch.object(g['subprocess'],'run',side_effect=[Mock(stdout=b'Fixture notification'),Mock()]) as run:
            app['avisos_vista']('history')
            self.assertEqual(run.call_args_list[0].args[0],['makoctl','history'])
            self.assertEqual(run.call_args_list[1].args[0][0],'zenity')
            self.assertEqual(run.call_args_list[1].kwargs['input'],'Fixture notification')
        with self.assertRaises(ValueError):app['avisos_vista']('not a mode')
    def test_help_mentions_new_controls(self):
        rows=(DESKTOP/'atajos.tsv').read_text(encoding='utf-8')
        for key in ('Super + Shift + Flechas','Super + Ctrl + N','Numpad 5','Super + Ctrl + Y'):
            self.assertIn(key,rows)
    @unittest.skipUnless(os.name=='posix','Linux file identity')
    def test_reopen_same_recent_does_not_rewrite(self):
        with tempfile.TemporaryDirectory() as t,patch.dict(os.environ,{'XDG_STATE_HOME':t}):
            f=Path(t)/'ultra/aplicaciones-recientes.json'
            app['history']('mousepad.desktop');a=f.stat()
            app['history']('mousepad.desktop');b=f.stat()
            self.assertEqual((a.st_ino,a.st_mtime_ns),(b.st_ino,b.st_mtime_ns))
            app['history']('brave.desktop')
            self.assertEqual(app['history'](),['brave.desktop','mousepad.desktop'])

if __name__=='__main__':unittest.main(verbosity=2)
