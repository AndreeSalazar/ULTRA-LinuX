#!/usr/bin/env python3
"""Native clipboard supervisor lifecycle, fake wl-paste; no actual clipboard access."""
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import unittest

BIN = '/usr/local/bin/ultra-portapapeles'
NATIVE = '/usr/local/bin/ultra-portapapeles-vigilar'
FAKE = """#!/usr/bin/python3
import json, os, sys, time
from pathlib import Path
kind = sys.argv[2]
assert sys.argv[1:] == ['--type',kind,'--watch','/usr/local/bin/ultra-portapapeles','guardar']
child = os.fork()
if child == 0:
    while True: time.sleep(60)
p=Path(os.environ['ULTRA_CLIP_TEST'])/kind
tmp=p.with_suffix('.tmp')
tmp.write_text(json.dumps({'leader':os.getpid(),'helper':child,'group':os.getpgrp(),'sid':os.getsid(0)}))
tmp.rename(p)
while True: time.sleep(60)
"""


def alive(pid):
    try:
        state = Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()[0]
        return state not in ('Z','X')
    except FileNotFoundError:
        return False


@unittest.skipUnless(os.name=='posix' and os.getuid()==1000 and Path(NATIVE).is_file(),'native desktop binary and UID 1000 required')
class Supervisor(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name)
        fake = self.path/'wl-paste'
        fake.write_text(FAKE)
        fake.chmod(0o700)
        env = os.environ.copy()
        env.update(PATH=str(self.path)+':'+env['PATH'], ULTRA_CLIP_TEST=str(self.path))
        self.proc = subprocess.Popen([BIN,'vigilar'],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
        self.addCleanup(self.cleanup)
        limit = time.monotonic()+5
        while not all((self.path/k).is_file() for k in ('text','image')):
            if self.proc.poll() is not None: self.fail(self.proc.stderr.read().decode())
            if time.monotonic()>limit: self.fail('Watchers did not start')
            time.sleep(.025)
        self.rows = [json.loads((self.path/k).read_text()) for k in ('text','image')]
        for row in self.rows:
            self.assertEqual(row['leader'],row['group'])
            self.assertEqual(row['leader'],row['sid'])
        self.assertEqual(Path(f'/proc/{self.proc.pid}/exe').resolve(),Path(NATIVE).resolve())

    def cleanup(self):
        if self.proc.poll() is None: self.proc.terminate()
        try: self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill(); self.proc.wait()
        # On a test failure forcibly clear only the fake process groups.
        for k in ('text','image'):
            try:
                row=json.loads((self.path/k).read_text())
                if alive(row['leader']) or alive(row['helper']): os.killpg(row['leader'],signal.SIGKILL)
            except (FileNotFoundError,ProcessLookupError): pass
        self.proc.stderr.close()

    def assert_clean(self):
        for row in self.rows:
            self.assertFalse(alive(row['leader']),row)
            self.assertFalse(alive(row['helper']),row)

    def test_graceful_shutdown_terminates_both_groups(self):
        self.proc.send_signal(signal.SIGTERM)
        self.assertEqual(self.proc.wait(timeout=5),0)
        self.assert_clean()

    def test_watcher_failure_terminates_peer_and_helpers(self):
        os.kill(self.rows[0]['leader'],signal.SIGKILL)
        self.assertEqual(self.proc.wait(timeout=5),1)
        self.assertIn(b'observador Wayland termino',self.proc.stderr.read())
        self.assert_clean()

    def test_hup_terminates_both_groups(self):
        self.proc.send_signal(signal.SIGHUP)
        self.assertEqual(self.proc.wait(timeout=5),0)
        self.assert_clean()


if __name__=='__main__': unittest.main(verbosity=2)
