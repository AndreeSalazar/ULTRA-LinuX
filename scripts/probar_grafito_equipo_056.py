#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Exercise real Equipo telemetry parsing and the bounded slow-query contract."""
import ast
import subprocess
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/"src/compositor-rust/wayland-lab/native-editor.py"
tree=ast.parse(SOURCE.read_text(encoding="utf8"))
names={"monitor_cpu","monitor_memory","monitor_gpu","monitor_sample"}
env={"Path":Path,"subprocess":subprocess}
exec(compile(ast.Module(body=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in names],type_ignores=[]),str(SOURCE),"exec"),env)
cpu,mem,gpu,sample=(env["monitor_"+n] for n in ("cpu","memory","gpu","sample"))
class TestEquipo(unittest.TestCase):
    def test_first_cpu_is_unknown(self):
        self.assertEqual(cpu("cpu 10 0 10 80 0 0 0 0",None),(None,(100,80)))
    def test_cpu_delta(self):
        self.assertEqual(cpu("cpu 20 0 20 150 10 0 0 0",(100,80)),(20.,(200,160)))
    def test_reset_cpu_is_unknown(self):
        self.assertEqual(cpu("cpu 1 0 1 8 0 0 0 0",(100,80)),(None,(10,8)))
        self.assertIsNone(cpu("cpu 10 0 10 80 0 0 0 0",(100,80))[0])
    def test_mem_available_not_free(self):
        self.assertEqual(mem("MemTotal: 16000 kB\nMemFree: 1000 kB\nMemAvailable: 12000 kB\n"),(4000,16000))
    def test_invalid_memory(self):
        for data in ["MemTotal: 0 kB\nMemAvailable: 0 kB","MemTotal: 100 kB\nMemAvailable: 200 kB","MemTotal: 100 MB\nMemAvailable: 2 kB"]:
            with self.assertRaises(ValueError):mem(data)
    def test_gpu_real_fields(self):
        self.assertEqual(gpu(" 461, 12288, 6, 49\n"),(461,12288,6,49))
    def test_ambiguous_or_invalid_gpu(self):
        for data in ["","1, 100, 2, 40\n1, 100, 2, 40","N/A, 10, 20, 50","70,60,10,40","1,100,101,40"]:
            with self.assertRaises(ValueError):gpu(data)
    def test_fast_sample_has_no_gpu_or_pss_query(self):
        with patch.object(subprocess,"run") as run,patch.object(Path,"open",side_effect=OSError):
            result,previous=sample((100,80),False,"123")
        self.assertEqual(result,{"cpu":None,"memory":None});self.assertIsNone(previous);run.assert_not_called()
    def test_slow_gpu_failure_is_explicit(self):
        for ret in [SimpleNamespace(returncode=1,stdout="1,100,0,40"),SimpleNamespace(returncode=0,stdout="N/A,100,0,40")]:
            with patch.object(Path,"open",side_effect=OSError),patch.object(subprocess,"run",return_value=ret) as run:
                result,_=sample(None,True,"123")
            self.assertIsNone(result["gpu"]);self.assertIsNone(result["pss"])
            self.assertEqual(run.call_args.kwargs["timeout"],0.6)
    def test_gpu_timeout_is_explicit(self):
        with patch.object(Path,"open",side_effect=OSError),patch.object(subprocess,"run",side_effect=subprocess.TimeoutExpired("nvidia-smi",0.6)):
            result,_=sample(None,True,"123")
        self.assertIsNone(result["gpu"])
class TestMonitorLifecycle(unittest.TestCase):
    def context(self):
        monitor=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=="monitor")
        active=dict(busy=False,paused=False,mapped=True,closed=False,generation=1,previous=None,slow_at=0.,timer=None)
        launched=[];removed=[];queued=[]
        class Thread:
            def __init__(self,target,daemon,name):self.target=target;self.daemon=daemon
            def start(self):launched.append(self)
        glib=SimpleNamespace(idle_add=lambda *x:queued.append(x),source_remove=removed.append,timeout_add_seconds=lambda sec,cb:51)
        ns=dict(active=active,GLib=glib,threading=SimpleNamespace(Thread=Thread),time=SimpleNamespace(monotonic=lambda:9.),pid="123",monitor_sample=lambda *x:({"cpu":None,"memory":None},None),apply=lambda *x:None)
        for n in monitor.body:
            if isinstance(n,ast.FunctionDef) and n.name in {"tick","invalidate","start_timer","stop_timer","on_unmap","on_destroy"}:
                exec(compile(ast.Module(body=[n],type_ignores=[]),str(SOURCE),"exec"),ns)
        return ns,launched,removed,queued
    def test_single_in_flight(self):
        e,threads,_,queued=self.context()
        for _ in range(10):e["tick"]()
        self.assertEqual(len(threads),1);self.assertTrue(threads[0].daemon)
        threads[0].target();self.assertEqual(len(queued),1)
    def test_no_samples_paused_unmapped_closed(self):
        for field,value in [("paused",True),("mapped",False),("closed",True)]:
            e,threads,*_=self.context();e["active"][field]=value;e["tick"]()
            self.assertFalse(threads)
    def test_unmap_revokes_generation_and_timer(self):
        e,threads,removed,_=self.context();e["start_timer"]();e["start_timer"]()
        self.assertEqual(len(threads),1);self.assertEqual(e["active"]["timer"],51)
        e["on_unmap"]();self.assertFalse(e["active"]["mapped"])
        self.assertEqual(e["active"]["generation"],2);self.assertEqual(removed,[51])
        self.assertIsNone(e["active"]["timer"])
    def test_destroy_revokes_timer(self):
        e,_,removed,_=self.context();e["start_timer"]();e["on_destroy"]()
        self.assertTrue(e["active"]["closed"]);self.assertEqual(removed,[51])
if __name__=="__main__":unittest.main(verbosity=2)
