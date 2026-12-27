#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Test actual durable writes and the four ULTRA consumers in temporary files."""
import os, runpy, tempfile, unittest, stat, sys
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
BIN=ROOT/'src/rootfs/bin'
persist=runpy.run_path(str(BIN/'ultra_persistencia.py'))['guardar_bytes']
sound=runpy.run_path(str(BIN/'ultra-sonido'))['atomic']
entry=runpy.run_path(str(BIN/'ultra-entrada'))['save']
screen=runpy.run_path(str(BIN/'ultra-pantallas'))['change']
library=runpy.run_path(str(BIN/'ultra-bibliotecas.py'))['atomic_json']

@unittest.skipUnless(os.name=='posix','Linux permissions and inode semantics')
class Persistence(unittest.TestCase):
    def setUp(self):
        t=tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.root=Path(t.name).resolve()
    @staticmethod
    def identity(p):
        s=p.stat()
        return s.st_ino,s.st_mtime_ns,s.st_size
    def test_exact_no_fsync_or_replace(self):
        p=self.root/'state'
        self.assertTrue(persist(p,b'content'))
        before=self.identity(p)
        with patch('os.replace') as replace,patch('os.fsync') as sync:
            self.assertFalse(persist(p,b'content'))
            replace.assert_not_called();sync.assert_not_called()
        self.assertEqual(before,self.identity(p))
        self.assertTrue(persist(p,b'change!'));self.assertEqual(p.read_bytes(),b'change!')
    def test_wrong_mode_corrected(self):
        p=self.root/'state';p.write_bytes(b'content');p.chmod(0o644)
        self.assertTrue(persist(p,b'content'))
        self.assertEqual(stat.S_IMODE(p.stat().st_mode),0o600)
    def test_symlink_fifo_redirected_parent_not_followed(self):
        p=self.root/'target';p.write_bytes(b'untouched')
        link=self.root/'link';link.symlink_to(p)
        with self.assertRaises(OSError):persist(link,b'other')
        fifo=self.root/'fifo';os.mkfifo(fifo)
        with self.assertRaises(ValueError):persist(fifo,b'other')
        folder=self.root/'real';folder.mkdir();linkdir=self.root/'redirect';linkdir.symlink_to(folder)
        with self.assertRaises(ValueError):persist(linkdir/'x',b'new')
        self.assertEqual(p.read_bytes(),b'untouched')
        self.assertFalse((folder/'x').exists())
    def test_failed_replace_preserves_original(self):
        p=self.root/'state';persist(p,b'old')
        with patch('os.replace',side_effect=OSError('failure')):
            with self.assertRaises(OSError):persist(p,b'new')
        self.assertEqual(p.read_bytes(),b'old')
        self.assertEqual(list(self.root.iterdir()),[p])
    def test_consumer_formats_and_inode(self):
        inp=entry.__globals__['DEFAULT']
        entries=[(sound,self.root/'sound.conf','raw text',0o644),
                 (entry,self.root/'entry.json',inp,None),
                 (screen.__globals__['atomic_json'],self.root/'screen.json',dict(k=1),None),
                 (library,self.root/'library.json',dict(k='café'),0o644)]
        for f,p,value,mode in entries:
            args=(p,value) if mode is None else (p,value,mode)
            self.assertTrue(f(*args));before=self.identity(p)
            self.assertFalse(f(*args));self.assertEqual(before,self.identity(p))
    def test_same_monitor_no_watchdog_or_ipc_write(self):
        g=screen.__globals__
        current=dict(name='HEADLESS-1',width=1280,height=720,refreshRate=60,
                     x=0,y=0,scale=1,transform=0,availableModes=['1280x720@60.00Hz'])
        old=g['snapshot'](current);profile=self.root/'profile.json'
        with patch.dict(g,{'monitors':lambda:[current]}),patch.object(g['subprocess'],'Popen') as spawn,patch.dict(g,{'apply':lambda *_:self.fail('unexpected mode change'),'choose':lambda *_:self.fail('unexpected confirmation')}):
            self.assertTrue(screen(old,old,self.root,profile))
            before=self.identity(profile)
            self.assertTrue(screen(old,old,self.root,profile))
            self.assertEqual(before,self.identity(profile));spawn.assert_not_called()
        self.assertEqual(list(self.root.iterdir()),[profile])
    def test_startup_receipt_only_after_success_and_same_session(self):
        g=entry.__globals__
        home=self.root/'home';home.mkdir()
        runtime=self.root/'runtime';runtime.mkdir(mode=0o700)
        env=dict(HOME=str(home),XDG_RUNTIME_DIR=str(runtime),HYPRLAND_INSTANCE_SIGNATURE='fixture-1')
        original=g['DEFAULT']
        with patch.dict(os.environ,env),patch.dict(g,{'snapshot':lambda:original.copy()}),patch.object(sys,'argv',['entrada','restaurar']),patch.dict(g,{'commit':lambda *_:(_ for _ in ()).throw(ValueError('apply failed'))}):
            with self.assertRaises(ValueError):g['main']()
            self.assertFalse(g['inicio_confirmado'](g['marca_inicio']()))
        calls=[]
        def commit(*args):
            calls.append(args)
            return original.copy()
        with patch.dict(os.environ,env),patch.dict(g,{'snapshot':lambda:original.copy(),'commit':commit}):
            with patch.object(sys,'argv',['entrada','restaurar']):g['main']()
            self.assertEqual(len(calls),1)
            with patch.object(sys,'argv',['entrada','restaurar-inicio']):g['main']()
            self.assertEqual(len(calls),1)
            # Real later config reload must still restore.
            with patch.object(sys,'argv',['entrada','restaurar']):g['main']()
            self.assertEqual(len(calls),2)
            # Different instance must not inherit the receipt.
            with patch.dict(os.environ,{'HYPRLAND_INSTANCE_SIGNATURE':'fixture-2'}),patch.object(sys,'argv',['entrada','restaurar-inicio']):g['main']()
            self.assertEqual(len(calls),3)

if __name__=='__main__': unittest.main(verbosity=2)
