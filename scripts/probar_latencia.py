#!/usr/bin/env python3
"""Portable fixtures for latency deltas and fullscreen-game policy."""
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

BIN=Path(__file__).resolve().parents[1]/'src/rootfs/bin'
lat=runpy.run_path(str(BIN/'ultra-latencia'))
game=runpy.run_path(str(BIN/'ultra-modo-juego'))


class Latencia(unittest.TestCase):
    def test_psi_missing_and_global_cpu_full(self):
        text='some avg10=0.0 total=1234\nfull total=5\n'
        self.assertEqual(lat['psi'](text,True),{'some':1234})
        self.assertEqual(lat['psi'](''),{})

    def test_cpu_ticks_without_double_counting_guest(self):
        self.assertEqual(lat['cpu_ticks']('cpu0 10 5 20 30 4 2 3 0 999 999\n'),{'cpu0':(74,30,4,5)})

    def test_deltas_resets_and_missing(self):
        a=dict(counters={'a':10,'b':80,'gone':9},cores={'cpu0':(100,40,10,4)},mem_available_kib=100)
        b=dict(counters={'a':30,'b':0,'new':100},cores={'cpu0':(200,65,15,14)},mem_available_kib=90)
        row=lat['interval'](a,b,100_000_000)
        self.assertEqual(row['delta'],{'a':20})
        self.assertEqual(row['cpu']['cpu0'],dict(busy_pct=70.0,iowait_pct=5.0,irq_pct=10.0))
        self.assertEqual(row['interval_ms'],100)

    def test_bounded_sampling_no_catchup(self):
        class Clock:
            now=0
            def read(self):return self.now
            def sleep(self,seconds):self.now+=round(seconds*1e9)
        clock=Clock()
        def get():
            clock.now+=1_000_000
            return dict(counters={'a':clock.now},cores={},mem_available_kib=None)
        rows=list(lat['measure'](1,get,clock.read,clock.sleep))
        self.assertEqual(len(rows),9)
        self.assertTrue(all(r['interval_ms']>=100 for r in rows))

    def test_fullscreen_native_and_proton(self):
        for name in ('dota2','Dota 2','dota_linux64','steam_app_570','DyingLightGame.exe','gamescope'):
            self.assertTrue(game['es_juego']({'class':name,'fullscreen':2}),name)
            self.assertFalse(game['es_juego']({'class':name,'fullscreen':0}))
        self.assertFalse(game['es_juego']({'class':'Brave-browser','fullscreen':2}))

    def test_failed_game_mode_does_not_claim_active(self):
        vigia=game['Vigia']()
        env=vigia.evaluar.__func__.__globals__
        with patch.dict(env,ventana_activa=lambda:{'class':'dota2','fullscreen':2},
                        personalizar=lambda _:False):
            vigia.evaluar(); self.assertFalse(vigia.activo)
        vigia.reintentar_desde=0
        with patch.dict(env,ventana_activa=lambda:{'class':'dota2','fullscreen':2},
                        personalizar=lambda _:True):
            vigia.evaluar(); self.assertTrue(vigia.activo)


if __name__=='__main__':
    unittest.main()
