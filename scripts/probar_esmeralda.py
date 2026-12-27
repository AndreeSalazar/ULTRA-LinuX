#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
import json, os, runpy, tempfile, unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'src/rootfs/bin'
DESKTOP=ROOT/'src/rootfs/desktop'
class Esmeralda(unittest.TestCase):
    def setUp(self):
        t=tempfile.TemporaryDirectory();self.addCleanup(t.cleanup)
        self.root=Path(t.name).resolve()
        self.p=runpy.run_path(str(BIN/'ultra-personalizar'))
        self.g=self.p['generar'].__globals__
        self.g.update(ETC=DESKTOP,TEMA=self.root/'tema')
    def test_real_palette_and_raster(self):
        state=dict(self.p['DEFECTO'],**{})
        state.update(self.p['PERFILES']['esmeralda'])
        routes=self.p['generar'](state)
        css=routes['WAYBAR_CSS'].read_text()
        self.assertIn('#58f5a4',css)
        self.assertIn('#e9ba55',css)
        self.assertIn('#ff2a4f',css)
        self.assertNotIn('animation:',css)
        self.assertIn('background=101d19ff',routes['FUZZEL_INI'].read_text())
        self.assertIn('#101d19ff',routes['MAKO_CONF'].read_text())
        self.assertIn('#58f5a4',(self.root/'tema/centro.css').read_text())
        png=routes['FONDO'];head=png.read_bytes()[:24]
        self.assertEqual(head[:8],b'\x89PNG\r\n\x1a\n')
        self.assertEqual((int.from_bytes(head[16:20],'big'),int.from_bytes(head[20:24],'big')),(1920,1080))
        self.assertNotIn('VIVO',routes)
        snapshot={p:(p.stat().st_ino,p.stat().st_mtime_ns) for p in (self.root/'tema').rglob('*') if p.is_file()}
        self.p['generar'](state)
        self.assertEqual(snapshot,{p:(p.stat().st_ino,p.stat().st_mtime_ns) for p in snapshot})
    def test_migration_once(self):
        entry=runpy.run_path(str(BIN/'ultra-tema'))
        config=self.root/'config'; dest=config/'ultra/personal.json'
        dest.parent.mkdir(parents=True)
        original=b'{"acento":"hielo","fondo":"grafito","dock":"oculto","reloj":"12h","cursor":"32"}'
        dest.write_bytes(original)
        entry['migrate_esmeralda'](config)
        state=json.loads(dest.read_text())
        self.assertEqual((state['acento'],state['fondo']),('esmeralda','esmeralda'))
        self.assertEqual((state['dock'],state['reloj'],state['cursor']),('oculto','12h','32'))
        self.assertEqual((config/'ultra/tema-respaldo-esmeralda-r1/personal.json.bak').read_bytes(),original)
        state['acento']='hielo';dest.write_text(json.dumps(state))
        before=dest.stat().st_mtime_ns
        entry['migrate_esmeralda'](config)
        self.assertEqual(json.loads(dest.read_text())['acento'],'hielo')
        self.assertEqual(dest.stat().st_mtime_ns,before)
    def test_preserve_other_palettes(self):
        text='#5ad8ff #e9ba55 #ff2a4f #191c24'
        self.assertEqual(self.p['recolorear'](text,'#c03bff'),'#c03bff #e9ba55 #ff2a4f #191c24')
if __name__=='__main__': unittest.main(verbosity=2)
