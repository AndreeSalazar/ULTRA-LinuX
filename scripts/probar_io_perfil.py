#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Pure policy test; never opens physical sysfs or changes OS settings."""
import os
import runpy
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from types import SimpleNamespace

target=Path(__file__).resolve().parents[1]/'src/rootfs/bin/ultra-io-perfil'
if os.name=='nt':
    with patch.dict(sys.modules,{'fcntl':SimpleNamespace()}):
        io=runpy.run_path(str(target))
else:
    io=runpy.run_path(str(target))


class FakeKernel:
    def __init__(self, original=None, choices='none [mq-deadline] kyber'):
        self.proc=Path('/fixture/proc')
        self.disk=Path('/fixture/sys/block/sda')
        self.orig=original or dict(dirty_background_bytes=0,dirty_background_ratio=10,
                                   dirty_bytes=0,dirty_ratio=20)
        self.values={self.disk/'queue/scheduler':choices,self.disk/'queue/read_ahead_kb':'128',
                     self.disk/'queue/max_sectors_kb':'512',self.disk/'queue/max_hw_sectors_kb':'1024',
                     self.disk/'queue/wbt_lat_usec':'8000'}
        self.values.update({self.proc/'sys/vm'/k:str(v) for k,v in self.orig.items()})
        self.writes=[]
        self.fail=None

    def read(self,path):
        return self.values[path]

    def write(self,path,value):
        self.writes.append((path.name,value))
        if self.fail==path.name:
            self.fail=None
            raise OSError('injected failure')
        if path.name=='scheduler':
            _,choices=io['scheduler'](self.values[path])
            self.values[path]=' '.join('['+k+']' if k==str(value) else k for k in choices)
        elif path.name in ('read_ahead_kb','max_sectors_kb','wbt_lat_usec'):
            self.values[path]=str(value)
        else:
            self.values[path]=str(value)
            pairs={'dirty_background_bytes':'dirty_background_ratio','dirty_background_ratio':'dirty_background_bytes',
                   'dirty_bytes':'dirty_ratio','dirty_ratio':'dirty_bytes'}
            self.values[path.with_name(pairs[path.name])]='0'

    def original(self):
        sel,choices=io['scheduler'](self.values[self.disk/'queue/scheduler'])
        return dict(scheduler=sel,available=choices,vm=self.orig.copy(),
                    wbt_lat_usec=self.values[self.disk/'queue/wbt_lat_usec'],
                    read_ahead_kb=int(self.values[self.disk/'queue/read_ahead_kb']),
                    max_sectors_kb=int(self.values[self.disk/'queue/max_sectors_kb']),
                    max_hw_sectors_kb=int(self.values[self.disk/'queue/max_hw_sectors_kb']))

    def test(self,profile,action):
        initial=self.values.copy()
        try:
            io['experiment'](self.disk,self.original(),profile,action,self.proc,self.write,self.read)
        finally:
            if self.values!=initial:
                raise AssertionError('Restoration mismatch: '+str(self.values))


class Profiles(unittest.TestCase):
    def test_no_change_baseline(self):
        k=FakeKernel()
        k.test('base',lambda:None)
        self.assertEqual(k.writes,[])

    def test_kyber_only(self):
        k=FakeKernel()
        k.test('kyber',lambda:self.assertIn('[kyber]',k.values[k.disk/'queue/scheduler']))
        self.assertEqual(k.writes,[('scheduler','kyber'),('scheduler','mq-deadline')])

    def test_combined_and_restore_ratios(self):
        k=FakeKernel()
        def during():
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_background_bytes'],str(64*1024**2))
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_bytes'],str(256*1024**2))
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_ratio'],'0')
            self.assertIn('[kyber]',k.values[k.disk/'queue/scheduler'])
        k.test('combinado',during)

    def test_restore_original_bytes(self):
        k=FakeKernel(dict(dirty_background_bytes=32000000,dirty_background_ratio=0,
                          dirty_bytes=128000000,dirty_ratio=0))
        k.test('escritura',lambda:None)
        self.assertNotIn('scheduler',[row[0] for row in k.writes])

    def test_unavailable_kyber_does_not_touch_global_vm(self):
        k=FakeKernel(choices='none [mq-deadline]')
        with self.assertRaises(ValueError):k.test('combinado',lambda:None)
        self.assertEqual(k.writes,[])

    def test_partial_write_rollback(self):
        k=FakeKernel()
        k.fail='dirty_bytes'
        with self.assertRaises(OSError):k.test('combinado',lambda:None)

    def test_action_failure_rollback(self):
        k=FakeKernel()
        def fail():raise RuntimeError('action failed')
        with self.assertRaisesRegex(RuntimeError,'action failed'):k.test('combinado',fail)

    @unittest.skipUnless(os.name=='posix','synthetic Linux sysfs symlinks')
    def test_identifies_only_the_expected_mounted_ssd(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            proc=root/'proc'
            sysroot=root/'sys'
            disk=sysroot/'devices'/'block'/'sda'
            part=disk/'sda3'
            for directory in (proc/'self',sysroot/'dev/block',sysroot/'block',
                              part,disk/'device',disk/'queue'):
                directory.mkdir(parents=True,exist_ok=True)
            (sysroot/'dev/block/8:3').symlink_to(part,target_is_directory=True)
            (sysroot/'block/sda').symlink_to(disk,target_is_directory=True)
            fields={part/'partition':'3',disk/'device/model':'KINGSTON SA400S3   ',
                    disk/'size':'937703088',disk/'queue/rotational':'0',disk/'ro':'0'}
            for path,value in fields.items():path.write_text(value+'\n')
            mount=proc/'self/mountinfo'
            mount.write_text('30 1 8:3 / /juegos rw - ext4 /dev/sda3 rw\n')
            self.assertEqual(io['locate_games'](proc,sysroot),disk)
            (disk/'size').write_text('1234\n')
            with self.assertRaises(ValueError):io['locate_games'](proc,sysroot)
            (disk/'size').write_text('937703088\n')
            mount.write_text('30 1 8:3 /otra /juegos rw - ext4 /dev/sda3 rw\n')
            with self.assertRaises(ValueError):io['locate_games'](proc,sysroot)

    def test_lectura_keeps_scheduler_and_vm(self):
        k=FakeKernel()
        k.test('lectura',lambda:self.assertEqual(k.values[k.disk/'queue/read_ahead_kb'],'512'))
        self.assertEqual(k.writes,[('read_ahead_kb',512),('read_ahead_kb',128)])

    def test_carga_combines_without_changing_scheduler(self):
        k=FakeKernel()
        def during():
            self.assertEqual(k.values[k.disk/'queue/read_ahead_kb'],'512')
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_bytes'],str(256*1024**2))
            self.assertIn('[mq-deadline]',k.values[k.disk/'queue/scheduler'])
        k.test('carga',during)
        self.assertNotIn('scheduler',[x[0] for x in k.writes])

    def test_carga_failure_rolls_back_all(self):
        k=FakeKernel()
        k.fail='read_ahead_kb'
        with self.assertRaises(OSError):k.test('carga',lambda:None)

    def test_action_failure_restores_read_ahead_and_vm(self):
        k=FakeKernel()
        def fail():raise RuntimeError('action failed')
        with self.assertRaisesRegex(RuntimeError,'action failed'):k.test('carga',fail)

    def test_unverified_read_ahead_never_touches_vm(self):
        k=FakeKernel()
        original=k.original()
        original['read_ahead_kb']=None
        with self.assertRaises(ValueError):
            io['experiment'](k.disk,original,'carga',lambda:None,k.proc,k.write,k.read)
        self.assertEqual(k.writes,[])

    def test_trozos_caps_requests_without_changing_other_policy(self):
        k=FakeKernel()
        k.test('trozos',lambda:self.assertEqual(k.values[k.disk/'queue/max_sectors_kb'],'128'))
        self.assertEqual(k.writes,[('max_sectors_kb',128),('max_sectors_kb',512)])

    def test_trozos_does_not_increase_small_limit(self):
        k=FakeKernel()
        k.values[k.disk/'queue/max_sectors_kb']='64'
        k.test('trozos',lambda:self.assertEqual(k.values[k.disk/'queue/max_sectors_kb'],'64'))
        self.assertEqual(k.writes,[])

    def test_tubo_uses_kyber_chunks_and_writeback(self):
        k=FakeKernel()
        def during():
            self.assertIn('[kyber]',k.values[k.disk/'queue/scheduler'])
            self.assertEqual(k.values[k.disk/'queue/max_sectors_kb'],'128')
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_bytes'],str(256*1024**2))
            self.assertEqual(k.values[k.disk/'queue/read_ahead_kb'],'128')
        k.test('tubo',during)

    def test_tubo_cap_failure_rolls_back_everything(self):
        k=FakeKernel()
        k.fail='max_sectors_kb'
        with self.assertRaises(OSError):k.test('tubo',lambda:None)

    def test_tubo_action_failure_rolls_back_everything(self):
        k=FakeKernel()
        def fail():raise RuntimeError('action failed')
        with self.assertRaisesRegex(RuntimeError,'action failed'):k.test('tubo',fail)

    def test_tubo_unverified_or_unsupported_no_write(self):
        k=FakeKernel()
        original=k.original()
        original['max_hw_sectors_kb']=None
        with self.assertRaises(ValueError):
            io['experiment'](k.disk,original,'tubo',lambda:None,k.proc,k.write,k.read)
        self.assertEqual(k.writes,[])
        k=FakeKernel(choices='none [mq-deadline]')
        with self.assertRaises(ValueError):k.test('tubo',lambda:None)
        self.assertEqual(k.writes,[])

    def test_tubo_fuerte(self):
        k=FakeKernel()
        def during():
            self.assertIn('[kyber]',k.values[k.disk/'queue/scheduler'])
            self.assertEqual(k.values[k.disk/'queue/max_sectors_kb'],'128')
            self.assertEqual(k.values[k.disk/'queue/read_ahead_kb'],'256')
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_background_bytes'],str(32*1024**2))
            self.assertEqual(k.values[k.proc/'sys/vm/dirty_bytes'],str(128*1024**2))
        k.test('tubo-fuerte',during)

    def test_tubo_fuerte_restores_everything_after_partial_failure(self):
        for field in ('scheduler','dirty_background_bytes','dirty_bytes','read_ahead_kb','max_sectors_kb'):
            with self.subTest(field=field):
                k=FakeKernel()
                k.fail=field
                with self.assertRaises(OSError):k.test('tubo-fuerte',lambda:None)

    def test_tubo_fuerte_rejects_unknown_queue_before_write(self):
        k=FakeKernel()
        original=k.original()
        original['read_ahead_kb']=None
        with self.assertRaises(ValueError):
            io['experiment'](k.disk,original,'tubo-fuerte',lambda:None,k.proc,k.write,k.read)
        self.assertEqual(k.writes,[])

    def test_tubo_fuerte_preserves_smaller_request_cap(self):
        k=FakeKernel()
        k.values[k.disk/'queue/max_sectors_kb']='64'
        k.test('tubo-fuerte',lambda:self.assertEqual(k.values[k.disk/'queue/max_sectors_kb'],'64'))
        self.assertNotIn('max_sectors_kb',[x[0] for x in k.writes])

    def test_measurement_target_only_and_absence_not_zero(self):
        latency=runpy.run_path(str(target.with_name('ultra-latencia')))
        rows=[dict(interval_ms=1000,delta={'psi_global_io_some_us':100000},
                   disks={'sda':{'read_bytes':512,'write_bytes':1024,'read_ops':1},
                          'sdb':{'read_bytes':9000,'write_bytes':9000}})]
        out=io['window_report'](rows,'sda',latency)
        self.assertEqual((out['read_bytes'],out['write_bytes'],out['disk_intervals']),(512,1024,1))
        self.assertEqual(out['metrics']['psi_global_io_some_pct']['maximum'],10)
        self.assertFalse(any('sdb' in k for k in out['metrics']|out['events']))
        absent=io['window_report'](rows,'sdc',latency)
        self.assertIsNone(absent['read_bytes'])
        self.assertEqual(absent['disk_intervals'],0)

    def test_measured_wait_is_bounded_and_interruptible(self):
        elapsed=[0]
        latency=dict(snap=lambda:{},interval=lambda a,b,dt:dict(interval_ms=dt/1e6,disks={}),
                     summarize=lambda rows:{'intervals':len(rows)})
        def sleep(t):elapsed[0]+=round(t*1e9)
        out=io['measured_wait'](3,lambda:False,'sda',latency,lambda:elapsed[0],sleep)
        self.assertEqual((out['intervals'],elapsed[0]),(3,3_000_000_000))
        elapsed[0]=0
        out=io['measured_wait'](30,lambda:elapsed[0]>=2_000_000_000,'sda',latency,lambda:elapsed[0],sleep)
        self.assertLessEqual(elapsed[0],2_000_000_000)
        self.assertLess(out['intervals'],30)

    def test_wbt_isolated_and_restores(self):
        k=FakeKernel()
        k.test('tubo-wbt',lambda:self.assertEqual(k.values[k.disk/'queue/wbt_lat_usec'],'2000'))
        self.assertEqual(k.writes,[('wbt_lat_usec',2000),('wbt_lat_usec','8000')])

    def test_wbt_disabled_and_stricter(self):
        for old,new in [('0','2000'),('1000','1000')]:
            k=FakeKernel()
            k.values[k.disk/'queue/wbt_lat_usec']=old
            k.test('tubo-wbt',lambda:self.assertEqual(k.values[k.disk/'queue/wbt_lat_usec'],new))
            if old==new:self.assertEqual(k.writes,[])

    def test_wbt_rejects_unknown_or_kyber(self):
        for old,sched in [(None,'none [mq-deadline] kyber'),('8000','none mq-deadline [kyber]'),('-1','none [mq-deadline] kyber')]:
            k=FakeKernel(choices=sched)
            k.values[k.disk/'queue/wbt_lat_usec']=old
            with self.assertRaises(ValueError):k.test('tubo-wbt',lambda:None)
            self.assertEqual(k.writes,[])

    def test_wbt_rollback_on_failure(self):
        k=FakeKernel();k.fail='wbt_lat_usec'
        with self.assertRaises(OSError):k.test('tubo-wbt',lambda:None)
        k=FakeKernel()
        def fail():raise RuntimeError('action failed')
        with self.assertRaisesRegex(RuntimeError,'action failed'):k.test('tubo-wbt',fail)

    def test_cgroup_parser_filters_device_and_counter(self):
        self.assertEqual(io['io_fields']('8:0 rbytes=7 wbytes=9 rios=1\n8:16 rbytes=99','8:0'),
                         dict(rbytes=7,wbytes=9,rios=1))
        self.assertIsNone(io['io_fields']('8:16 rbytes=5','8:0'))
        self.assertIsNone(io['io_fields']('8:0 wbytes=5 wbytes=6','8:0'))
        self.assertIsNone(io['io_fields']('8:0 wbytes=-1','8:0'))
        self.assertEqual(io['memory_fields']('file 128\npgmajfault 3\nunknown 1'),{'file':128,'pgmajfault':3})
        self.assertEqual(io['memory_fields']('file 128\nfile 5'),{})

    def test_cgroup_delta_never_invents_or_subtracts_reset(self):
        a=dict(identity=(1,2),memory={'file':200,'workingset_refault_file':3,'pgscan':50},io={'rbytes':1,'wbytes':5})
        b=dict(identity=(1,2),memory={'file':300,'workingset_refault_file':8,'pgscan':1},io={'rbytes':9,'wbytes':0},current=1000,maximum=2000)
        v=io['cgroup_interval'](a,b)
        self.assertEqual(v['cache'],{'file':300})
        self.assertEqual(v['counters'],{'workingset_refault_file':5})
        self.assertEqual(v['io'],{'rbytes':8})
        self.assertEqual(io['cgroup_interval'](a,{**b,'identity':(1,3)}),{})
        self.assertIsNone(io['cgroup_interval'](a,{**b,'io':None})['io'])

    def test_cgroup_report_and_weighted_latency(self):
        latency=runpy.run_path(str(target.with_name('ultra-latencia')))
        rows=[dict(interval_ms=1000,delta={},disks={'sda':{'read_ops':1,'read_bytes':512,'write_bytes':0,'read_mean_ms':10}},
                   cgroup=dict(cache={'file':100},counters={'pgscan':2},current=200,maximum=500,io={'rbytes':3})),
              dict(interval_ms=1000,delta={},disks={'sda':{'read_ops':3,'read_bytes':1536,'write_bytes':0,'read_mean_ms':2}},
                   cgroup=dict(cache={'file':200},counters={'pgscan':4},current=300,maximum=500,io=None))]
        report=io['window_report'](rows,'sda',latency)
        self.assertEqual(report['read_weighted_mean_ms'],4)
        self.assertIsNone(report['write_weighted_mean_ms'])
        cg=report['session_cgroup']
        self.assertEqual(cg['cache_peak_bytes'],{'file':200})
        self.assertEqual(cg['cache_counter_delta'],{'pgscan':6})
        self.assertEqual(cg['io_intervals'],1)
        self.assertEqual(cg['memory_current_peak_bytes'],300)

    def test_cache_budget_gate(self):
        state=dict(available=4*1024**3,current=8*1024**3,limit=14*1024**3,max_events=3,cpu=0,io=0,memory=0)
        self.assertIsNone(io['cache_gate'](state,state,8*1024**2))
        for field,val,reason in [('available',1024,'ram-global'),('current',14*1024**3,'ram-sesion'),
                ('max_events',4,'limite-memoria-activo'),('io',11,'presion'),('memory',2,'presion'),
                ('cpu',20,'presion'),('io',None,'contadores-no-disponibles')]:
            self.assertEqual(io['cache_gate']({**state,field:val},state,8*1024**2),reason)

    def test_cache_path_never_escapes(self):
        for path in ('/etc/passwd','../file','a/../b','a//b','a/./b','a/',''):
            with self.assertRaises(ValueError):io['cache_path_parts'](path)
        self.assertEqual(io['cache_path_parts']('steamapps/common/Game/file.pak'),
                         ['steamapps','common','Game','file.pak'])

    @unittest.skipUnless(os.name=='posix','Linux file-descriptor guard')
    def test_cache_open_no_symlink_or_nonregular(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);(root/'sub').mkdir();(root/'sub/f').write_bytes(b'x')
            (root/'link').symlink_to(root/'sub',target_is_directory=True)
            (root/'sym').symlink_to(root/'sub/f')
            fd,st=io['open_cache_file'](root,'sub/f')
            os.close(fd);self.assertEqual(st.st_size,1)
            for path in ('link/f','sym','sub'):
                with self.assertRaises((OSError,ValueError)):io['open_cache_file'](root,path)

    def test_cache_batches_clip_and_stop(self):
        state=dict(available=4*1024**3,current=1,limit=5*1024**3,max_events=0,cpu=0,io=0,memory=0)
        with tempfile.TemporaryFile() as f:
            f.truncate(24*1024**2+7);st=os.fstat(f.fileno());calls=[]
            res=io['prefetch_range'](f.fileno(),st,0,1024**3,lambda:state,
                                     lambda fd,o,n:calls.append((o,n)),sleep=lambda n:None)
            self.assertEqual(res['advised_bytes'],24*1024**2+7)
            self.assertEqual(calls[-1],(24*1024**2,7));self.assertIsNone(res['resident_bytes'])
            calls.clear()
            def advise(fd,o,n):calls.append((o,n));state['io']=10
            res=io['prefetch_range'](f.fileno(),st,0,1024**3,lambda:state,advise,sleep=lambda n:None)
            self.assertEqual((res['reason'],len(calls)),('presion',1))
            with self.assertRaises(ValueError):
                io['prefetch_range'](f.fileno(),st,0,1024**3+1,lambda:state,advise)

    def test_cache_file_mutation_and_deadline(self):
        state=dict(available=4*1024**3,current=1,limit=5*1024**3,max_events=0,cpu=0,io=0,memory=0)
        with tempfile.TemporaryFile() as f:
            f.truncate(32*1024**2);st=os.fstat(f.fileno())
            def mutate(fd,o,n):os.ftruncate(fd,16*1024**2)
            res=io['prefetch_range'](f.fileno(),st,0,32*1024**2,lambda:state,mutate,sleep=lambda n:None)
            self.assertEqual((res['reason'],res['advised_bytes']),('archivo-cambiado',8*1024**2))
            st=os.fstat(f.fileno());elapsed=[0]
            def clock():return elapsed[0]
            def sleep(_):elapsed[0]=60
            res=io['prefetch_range'](f.fileno(),st,0,16*1024**2,lambda:state,
                    lambda fd,o,n:None,clock=clock,sleep=sleep)
            self.assertEqual((res['reason'],res['advised_bytes']),('plazo',8*1024**2))

    @unittest.skipUnless(os.name=='posix' and hasattr(os,'posix_fadvise'),'Linux fadvise')
    def test_real_fadvise_guest(self):
        state=dict(available=4*1024**3,current=1,limit=5*1024**3,max_events=0,cpu=0,io=0,memory=0)
        with tempfile.TemporaryFile() as f:
            f.write(b'ULTRA'*1024);f.flush();st=os.fstat(f.fileno())
            res=io['prefetch_range'](f.fileno(),st,0,1024**2,lambda:state,
                    lambda fd,o,n:os.posix_fadvise(fd,o,n,os.POSIX_FADV_WILLNEED))
            self.assertEqual(res['advised_bytes'],5120)
            self.assertIsNone(res['resident_bytes'])

    def test_scheduler_policy_validation(self):
        for bad in ('none kyber','[none] [kyber]','[none] bogus;',''):
            with self.assertRaises(ValueError):io['scheduler'](bad)


if __name__=='__main__':
    unittest.main()
