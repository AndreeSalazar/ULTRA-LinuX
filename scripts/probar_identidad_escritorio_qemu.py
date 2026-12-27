#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Test new login profile in the actual BusyBox shell and E selector in Linux PTY.
Does not rebuild EFI, mount a physical disk, or write the installed image.
"""
import hashlib
import io
import json
from pathlib import Path
import re
import shlex
import socket
import subprocess
import sys
import tarfile
import time

ROOT=Path(__file__).resolve().parents[1]
BUILD=ROOT/'build'
base=BUILD/'ultra-e-menu-057-20261227-110459'
disk=base/'boot-candidate.img'
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
assert disk.is_file() and kernel.is_file()
with kernel.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
assert disk.is_file()
out=BUILD/('identidad-escritorio-qemu-'+time.strftime('%Y%m%d-%H%M%S'))
out.mkdir()
probe=out/'probe.tar'
profile=ROOT/'src/rootfs/etc/profile'
menu=ROOT/'src/rootfs/bin/ultra-menu'
with tarfile.open(probe,'x') as tf:
    for name,p in [('tmp/ultra-profile-new',profile),('tmp/ultra-menu-new',menu),('tmp/probar_menu.py',ROOT/'scripts/probar_menu.py'),('tmp/ultra-grafito-experimental',ROOT/'src/rootfs/bin/ultra-grafito-experimental')]:
        i=tf.gettarinfo(str(p),name);i.mode=0o644;i.uid=i.gid=0
        with p.open('rb') as f:tf.addfile(i,f)
    # Only modify the fixture path, never the real /arch.
    b=profile.read_bytes().replace(b'/arch/usr/local/libexec/ultra-menu',b'/tmp/ultra-menu-no-existe')
    i=tarfile.TarInfo('tmp/ultra-profile-no-menu');i.mode=0o644;i.size=len(b)
    tf.addfile(i,io.BytesIO(b))
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu.log').open('wb');slog=(out/'serial.log').open('wb')
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','3072','-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on','-drive',f'file={probe},format=raw,if=virtio,readonly=on','-vga','virtio','-display','none','-nic','none','-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
c=None;pending=b'';seq=0;report=[]
def connect():
    for _ in range(100):
        try:return socket.create_connection(('127.0.0.1',port),timeout=1)
        except OSError:
            if q.poll() is not None:raise RuntimeError('VM exited')
            time.sleep(.2)
    raise RuntimeError('connect timeout')
def wait(pat,seconds=90):
    global pending
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        m=re.search(pat,pending)
        if m:
            b=pending[:m.end()];pending=pending[m.end():];return b
        if q.poll() is not None:raise RuntimeError('VM exited')
        try:
            b=c.recv(65536)
            if not b:raise RuntimeError('serial EOF')
            slog.write(b);slog.flush();pending+=b
        except socket.timeout:pass
    raise RuntimeError(f'timeout {pending[-2000:]!r}')
def cmd(command,seconds=90):
    global seq
    seq+=1;tag=f'BUSYBOX_WELCOME_{seq}:'
    c.sendall((command+f"; printf '\\n{tag}%s\\n' \"$?\"\n").encode())
    b=wait((tag+r'\d+\r?\n').encode(),seconds)
    t=b.decode(errors='replace').replace('\r','')
    report.append(t);print(t[-3000:],flush=True)
    assert re.search(tag+r'0\n',t)
    return b
def arch(command,seconds=90):
    return cmd('ultra-entrar /usr/bin/bash -c '+shlex.quote(command),seconds)
try:
    c=connect();c.settimeout(.3);wait(b'ultra:~#',120);cmd('stty -echo')
    cmd('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    cmd('/bin/sh -n /tmp/ultra-profile-new')
    plain=cmd('NO_COLOR=1 TERM=linux /bin/sh -c ". /tmp/ultra-profile-new"')
    assert b'Escribe E (o e) y pulsa Enter' in plain and b'GRAFITO' in plain and b'HYPRLAND - Onix' in plain and b'1 Estable 0.50 | 9 Experimental 0.57' in plain and b'Paquete 0.57.0-3 | 2 Diario | 8 Rescate' in plain
    assert b'\x1b[' not in plain
    rich=cmd("/bin/sh -c 'tty() { printf /dev/tty1; }; . /tmp/ultra-profile-new'")
    assert b'\x1b[1;36m' in rich and b'Escribe E (o e)' in rich
    dumb=cmd("TERM=dumb /bin/sh -c 'tty() { printf /dev/tty1; }; . /tmp/ultra-profile-new'")
    assert b'Escribe E (o e)' in dumb and b'\x1b[' not in dumb
    absent=cmd('NO_COLOR=1 /bin/sh -c ". /tmp/ultra-profile-no-menu"')
    assert b'ESCRITORIO NO DISPONIBLE' in absent and b'Escribe E (o e)' not in absent
    # Source in the actual console, then verify the uppercase function reaches the existing E backend.
    cmd('. /tmp/ultra-profile-new')
    c.sendall(b'E\n')
    t=wait(b'Al cerrar Grafito o Hyprland',30)
    assert b'CENTRO DE ESCRITORIO' in t
    c.sendall(b'6\r');wait(b'ultra:~#',20)
    # Current menu source, not installed EROFS, is exercised by real Linux Bash PTY.
    t=arch('bash -n /tmp/ultra-menu-new && python /tmp/probar_menu.py /tmp/ultra-menu-new /tmp/ultra-grafito-experimental',90)
    assert b'PTY real' in t and b'ULTRA_HYPRLAND_IDENTITY_PTY_PASS' in t
    marker='ULTRA_IDENTIDADES_QEMU_PASS (perfil fuente y menu PTY; EFI y EROFS no modificados)'
    report.append(marker);print(marker,flush=True)
finally:
    (out/'report.txt').write_text('\n'.join(report),encoding='utf8')
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();slog.close()
