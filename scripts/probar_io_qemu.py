#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Boot an existing synthetic ULTRA GPT read-only; test I/O guard and telemetry."""
import argparse
import pathlib
import re
import shlex
import socket
import subprocess
import tarfile
import time

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/'build').resolve()
ap=argparse.ArgumentParser()
ap.add_argument('--base',required=True)
opt=ap.parse_args()
disk=(ROOT/opt.base).resolve()
if not disk.is_relative_to(BUILD) or not disk.is_file() or disk.name!='prueba-gpt.img':
    raise SystemExit('se requiere imagen GPT sintetica de build/')
with disk.open('rb') as f:
    f.seek(512)
    if f.read(8)!=b'EFI PART': raise SystemExit('GPT ausente')
directory=BUILD/('io-qemu-'+time.strftime('%Y%m%d-%H%M%S'))
directory.mkdir()
bundle=directory/'io.tar'
files={}
for name in ('ultra','ultra-io-perfil','ultra-latencia','ultra-modo-juego'):
    src=ROOT/'src/rootfs/bin'/name
    files['usr/local/bin/'+name]=src
    files['tmp/ultra-io-pruebas/src/rootfs/bin/'+name]=src
for name in ('probar_io_perfil.py','probar_latencia.py'):
    files['tmp/ultra-io-pruebas/scripts/'+name]=ROOT/'scripts'/name
with tarfile.open(bundle,'x') as archive:
    for dest,src in files.items():
        info=archive.gettarinfo(str(src),dest)
        assert info.isreg()
        info.uid=info.gid=0
        info.mode=0o755
        with src.open('rb') as f:archive.addfile(info,f)
with socket.socket() as s:
    s.bind(('127.0.0.1',0))
    port=s.getsockname()[1]
qexe=pathlib.Path('C:/Program Files/qemu/qemu-system-x86_64.exe')
log=(directory/'qemu.log').open('wb'); serial=(directory/'serial.log').open('wb')
q=subprocess.Popen([str(qexe),'-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048',
    '-kernel',str(BUILD/'gestion-pc/ULTRA.EFI'),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
    '-drive',f'file={bundle},format=raw,if=virtio,readonly=on','-display','none','-nic','user,restrict=on',
    '-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],
    stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW)
pending=b''; c=None; seq=0
def wait_for(regex,limit=90):
    global pending
    end=time.monotonic()+limit
    while time.monotonic()<end:
        match=re.search(regex,pending)
        if match:
            out=pending[:match.start()]
            pending=pending[match.end():]
            return out,match
        if q.poll() is not None:raise RuntimeError('QEMU salio')
        try:
            data=c.recv(65536)
            if not data:raise RuntimeError('Serial EOF')
            serial.write(data);serial.flush();pending+=data
        except socket.timeout:pass
    raise RuntimeError(f'No respuesta: {pending[-300:]!r}')
def command(line,limit=60):
    global seq
    seq+=1
    c.sendall((line+f"; printf '\\nIOBANCO-{seq}:%s\\n' \"$?\"\n").encode())
    out,match=wait_for(fr'\r?\nIOBANCO-{seq}:(\d+)\r?\n'.encode(),limit)
    if int(match[1]):raise RuntimeError(out[-1400:])
    return out.decode(errors='replace')
try:
    for _ in range(100):
        try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
        except OSError:
            if q.poll() is not None:raise RuntimeError('QEMU no arranco')
            time.sleep(.2)
    else:raise RuntimeError('Serial no disponible')
    c.settimeout(.5)
    wait_for(b'ultra:~#',120)
    command('stty -echo')
    command('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    for test in ('probar_io_perfil.py','probar_latencia.py'):
        print(command('ultra-entrar /usr/bin/python -B /tmp/ultra-io-pruebas/scripts/'+test),flush=True)
    checks="""set +e
/usr/local/bin/ultra io estado
test $? -eq 1 || exit 1
/usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/local/bin/ultra io probar kyber 30
test $? -eq 1 || exit 1
/usr/local/bin/ultra io probar kyber 30
test $? -eq 1 || exit 1
"""
    print(command('ultra-entrar /usr/bin/bash -c '+shlex.quote(checks)),flush=True)
    # Real /proc sampler in guest only. The virtual drive's QEMU timing cannot
    # predict the physical SATA device and no sysctl is written.
    run='/usr/local/bin/ultra latencia 10 > /tmp/io-capture.jsonl && /usr/local/bin/ultra latencia analizar /tmp/io-capture.jsonl'
    out=command('ultra-entrar /usr/bin/bash -c '+shlex.quote(run),40)
    assert 'dirty_kib' in out and 'writeback_kib' in out and 'avg_queue' in out,out[-1200:]
    print('IO-TELEMETRIA-REAL-OK',flush=True)
    print('IO-GUARDIA-QEMU-OK',directory,flush=True)
finally:
    if c:c.close()
    if q.poll() is None:q.terminate()
    try:q.wait(timeout=15)
    except subprocess.TimeoutExpired:q.kill();q.wait()
    serial.close();log.close()
