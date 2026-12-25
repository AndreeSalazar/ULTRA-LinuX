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
        self.values={self.disk/'queue/scheduler':choices}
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
        else:
            self.values[path]=str(value)
            pairs={'dirty_background_bytes':'dirty_background_ratio','dirty_background_ratio':'dirty_background_bytes',
                   'dirty_bytes':'dirty_ratio','dirty_ratio':'dirty_bytes'}
            self.values[path.with_name(pairs[path.name])]='0'

    def original(self):
        sel,choices=io['scheduler'](self.values[self.disk/'queue/scheduler'])
        return dict(scheduler=sel,available=choices,vm=self.orig.copy())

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

    def test_scheduler_policy_validation(self):
        for bad in ('none kyber','[none] [kyber]','[none] bogus;',''):
            with self.assertRaises(ValueError):io['scheduler'](bad)


if __name__=='__main__':
    unittest.main()
