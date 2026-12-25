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

    def test_scheduler_version_and_wait_deltas(self):
        old=lat['sched_ticks']('version 17\ncpu0 0 0 0 0 0 0 1000000 2000000 2\n')
        new=lat['sched_ticks']('version 17\ncpu0 0 0 0 0 0 0 4000000 9000000 4\n')
        self.assertEqual(lat['sched_ticks']('version 99\ncpu0 0 0 0 0 0 0 1 2 3\n'),{})
        a=dict(counters={},cores={},scheduler=old,mem_available_kib=None)
        b=dict(a,scheduler=new)
        self.assertEqual(lat['interval'](a,b,100_000_000)['scheduler']['cpu0'],
                         dict(run_ms=3.0,wait_ms=7.0,slices=2))
        self.assertEqual(lat['interval'](b,a,100_000_000)['scheduler'],{})

    def test_whole_disk_identity_and_latency(self):
        a=lat['disk_ticks']('259 0 nvme0n1 1 0 8 2 2 0 9 3 0 5 6\n259 1 nvme0n1p1 1 0 2 3 1 0 2 3 0 4 5\n')
        b=lat['disk_ticks']('259 0 nvme0n1 3 0 18 12 3 0 19 9 0 10 15\n')
        self.assertEqual(list(a),['nvme0n1'])
        before=dict(counters={},cores={},disks=a,mem_available_kib=None)
        after=dict(before,disks=b)
        row=lat['interval'](before,after,100_000_000)['disks']['nvme0n1']
        self.assertEqual(row['read_bytes'],5120)
        self.assertEqual(row['read_mean_ms'],5.0)
        self.assertEqual(row['write_mean_ms'],6.0)
        replaced=dict(after,disks={'nvme0n1':(259,8,*b['nvme0n1'][2:])})
        self.assertEqual(lat['interval'](before,replaced,100_000_000)['disks'],{})

    def test_disk_flush_discard_queue_and_dirty_memory(self):
        a=lat['disk_ticks']('8 0 sda 10 0 80 20 20 0 160 30 1 50 60 2 0 16 8 3 12\n')
        b=lat['disk_ticks']('8 0 sda 12 0 96 24 23 0 184 45 2 70 150 3 0 24 14 5 32\n')
        before=dict(counters={},cores={},disks=a,mem_available_kib=100,dirty_kib=90,writeback_kib=0)
        after=dict(before,disks=b,mem_available_kib=98,dirty_kib=64,writeback_kib=16)
        row=lat['interval'](before,after,100_000_000)
        disk=row['disks']['sda']
        self.assertEqual(disk['flush_ops'],2)
        self.assertEqual(disk['flush_mean_ms'],10.0)
        self.assertEqual(disk['discard_mean_ms'],6.0)
        self.assertEqual(disk['avg_queue'],0.9)
        self.assertEqual(disk['in_flight'],2)
        self.assertEqual(row['dirty_kib'],64)
        self.assertEqual(row['writeback_kib'],16)
        summary=lat['summarize']([row])
        self.assertEqual(summary['events']['disks.sda.flush_ops'],2)
        self.assertEqual(summary['metrics']['disks.sda.flush_mean_ms']['maximum'],10)
        self.assertNotIn('flush_ops',lat['interval'](before,dict(after,disks={'sda':b['sda'][:11]}),100_000_000)['disks']['sda'])

    def test_analysis_missing_is_not_zero(self):
        data=lat['summarize']([dict(interval_ms=100,delta={'psi_global_cpu_some_us':50000,'oom_local_oom_kill':1},
                                  scheduler={'cpu0':{'wait_ms':77}},mem_available_kib=1024),
                               dict(interval_ms=100,delta={},mem_available_kib=None),{}])
        self.assertEqual(data['intervals'],2)
        self.assertEqual(data['invalid_rows'],1)
        self.assertEqual(data['metrics']['psi_global_cpu_some_pct']['maximum'],50)
        self.assertEqual(data['events']['oom_local_oom_kill'],1)
        self.assertNotIn('psi_global_memory_full_pct',data['metrics'])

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
