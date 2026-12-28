#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Boot an existing synthetic ULTRA GPT read-only; test I/O guard and telemetry."""
import argparse
import hashlib
import shutil
import http.server
import threading
import secrets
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
ap.add_argument('--package-erofs',help='Reconstruye una imagen EROFS validada desde overlay de laboratorio.')
ap.add_argument('--sha',help='SHA256 obligatorio de la imagen EROFS de entrada.')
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
candidate=None
stage=None
server=None
received={}
if opt.package_erofs:
    original=(ROOT/opt.package_erofs).resolve()
    if not original.is_relative_to(BUILD) or not original.is_file() or original.name!='sistema-pc.erofs':
        raise SystemExit('solo imagen de laboratorio')
    if not opt.sha or not re.fullmatch(r'[0-9a-f]{64}',opt.sha):raise SystemExit('SHA requerido')
    size=original.stat().st_size
    if not 0<size<4*1024**3 or size%4096:raise SystemExit('tamaño EROFS no esperado')
    if shutil.disk_usage(BUILD).free < size*2+2*1024**3:raise SystemExit('espacio insuficiente para reconstrucción')
    with original.open('rb') as f:
        if hashlib.file_digest(f,'sha256').hexdigest()!=opt.sha:raise SystemExit('SHA de entrada incorrecto')
    candidate=directory/'sistema-pc.erofs'
    stage=directory/'etapa.qcow2'
    qimg=pathlib.Path('C:/Program Files/qemu/qemu-img.exe')
    subprocess.run([str(qimg),'create','-f','qcow2',str(stage),'5G'],check=True,creationflags=subprocess.CREATE_NO_WINDOW)
    token='/'+secrets.token_urlsafe(18)
    class Upload(http.server.BaseHTTPRequestHandler):
        def log_message(self,*args):pass
        def do_PUT(self):
            try:
                length=int(self.headers.get('Content-Length','0'))
                if self.path!=token or not 0<length<4*1024**3 or received:
                    self.send_error(400);return
                digest=hashlib.sha256()
                with candidate.open('xb') as output:
                    remaining=length
                    while remaining:
                        data=self.rfile.read(min(remaining,4*1024**2))
                        if not data:raise OSError('copia incompleta')
                        output.write(data);digest.update(data);remaining-=len(data)
                received.update(bytes=length,sha256=digest.hexdigest())
                self.send_response(200);self.end_headers()
            except (OSError,ValueError):
                self.send_error(500)
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Upload)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    print('BASE VERIFICADA; OVERLAY DE LABORATORIO',flush=True)
    patch=directory/'patch.tar'
    with tarfile.open(patch,'x') as archive:
        for name in ('ultra','ultra-io-perfil','ultra-latencia'):
            src=ROOT/'src/rootfs/bin'/name
            info=archive.gettarinfo(str(src),'usr/local/bin/'+name)
            info.uid=info.gid=0;info.mode=0o755
            with src.open('rb') as f:archive.addfile(info,f)
    files['tmp/io-patch.tar']=patch
    files['tmp/paquetes.py']=BUILD/'gestion-pc/paquetes.py'
elif opt.sha:
    ap.error('--sha requiere --package-erofs')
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
    '-drive',f'file={bundle},format=raw,if=virtio,readonly=on',
    *(['-drive',f'file={stage},format=qcow2,if=virtio'] if stage else []),
    '-display','none','-nic','user,model=virtio-net-pci' if candidate else 'user,restrict=on',
    '-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],
    stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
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
    # Read-only on the synthetic guest disk; never enable a host controller.
    code="import runpy,json,pathlib; p=runpy.run_path('/usr/local/bin/ultra-io-perfil'); l=runpy.run_path('/usr/local/bin/ultra-latencia'); dev=pathlib.Path('/sys/block/vda/dev').read_text().strip(); m=p['measured_wait'](3,lambda:False,'vda',l,collect=lambda:p['cgroup_sample'](dev,pathlib.Path('/sys/fs/cgroup'))); assert m['disk_intervals']>=2; assert 'session_cgroup' in m; print(json.dumps(m)); print('IO-RADAR-REAL-OK')"
    radar=command('ultra-entrar /usr/bin/python -B -I -c '+shlex.quote(code),30)
    assert 'IO-RADAR-REAL-OK' in radar
    print(radar,flush=True)
    # Mount cgroup2 only inside QEMU. Read actual kernel controller data.
    cg_probe="""set -e
mkdir -p /tmp/ultra-radar-cg
mount -t cgroup2 -o nosuid,nodev,noexec cgroup2 /tmp/ultra-radar-cg
trap 'umount /tmp/ultra-radar-cg' EXIT
cat /tmp/ultra-radar-cg/cgroup.controllers
python -B -I -c 'import runpy,json,pathlib; p=runpy.run_path("/usr/local/bin/ultra-io-perfil"); l=runpy.run_path("/usr/local/bin/ultra-latencia"); dev=pathlib.Path("/sys/block/vda/dev").read_text().strip(); cg=pathlib.Path("/tmp/ultra-radar-cg"); m=p["measured_wait"](3,lambda:False,"vda",l,collect=lambda:p["cgroup_sample"](dev,cg)); assert m["session_cgroup"]["cache_peak_bytes"].get("file") is not None; print(json.dumps(m)); print("IO-CGROUP-REAL-OK")'
"""
    print(command('ultra-entrar /usr/bin/bash -c '+shlex.quote(cg_probe),30),flush=True)
    print('IO-GUARDIA-QEMU-OK',directory,flush=True)
    if candidate:
        network='for p in /sys/class/net/*; do iface=${p##*/}; [ "$iface" = lo ] && continue; ip link set "$iface" up; ip addr add 10.0.2.15/24 dev "$iface"; ip route replace default via 10.0.2.2; break; done; echo nameserver 10.0.2.3 > /etc/resolv.conf'
        command('ultra-entrar /usr/bin/bash -c '+shlex.quote(network))
        print(command('ultra-entrar /usr/bin/python /tmp/paquetes.py / erofs-utils',240),flush=True)
        pack=f"""set -euxo pipefail
sha256sum /dev/vda1 | grep -F '{opt.sha}'
mkdir -p /tmp/io-origen /tmp/io-etapa /tmp/io-nuevo
mount -t erofs -o ro /dev/vda1 /tmp/io-origen
test -s /tmp/io-origen/ULTRA-SISTEMA
# vdc is exclusively a new disposable 5GiB qcow2 stage.
mkfs.ext4 -F -q /dev/vdc
mount /dev/vdc /tmp/io-etapa
mkdir /tmp/io-etapa/upper /tmp/io-etapa/work /tmp/io-etapa/merged
mount -t overlay overlay -o lowerdir=/tmp/io-origen,upperdir=/tmp/io-etapa/upper,workdir=/tmp/io-etapa/work /tmp/io-etapa/merged
tar -xf /tmp/io-patch.tar -C /tmp/io-etapa/merged
mkfs.erofs --quiet --workers=2 -zlz4hc,level=8 -T 0 /tmp/io-etapa/sistema.erofs /tmp/io-etapa/merged
fsck.erofs /tmp/io-etapa/sistema.erofs
mount -t erofs -o ro,loop /tmp/io-etapa/sistema.erofs /tmp/io-nuevo
for f in ultra ultra-io-perfil ultra-latencia; do
  test -x /tmp/io-nuevo/usr/local/bin/$f
  cmp /tmp/io-nuevo/usr/local/bin/$f /usr/local/bin/$f
done
for f in ULTRA-SISTEMA usr/local/bin/ultra-ram usr/local/bin/ultra-terminal usr/local/bin/ultra-archivos etc/ultra/hyprland.lua usr/local/libexec/ultra-preparar-limites; do
  cmp "/tmp/io-nuevo/$f" "/tmp/io-origen/$f"
done
umount /tmp/io-nuevo
n=$(stat -c %s /tmp/io-etapa/sistema.erofs)
test "$n" -lt 4294967296
sum=$(sha256sum /tmp/io-etapa/sistema.erofs | cut -d' ' -f1)
curl -fsS -T /tmp/io-etapa/sistema.erofs http://10.0.2.2:{server.server_port}{token}
echo "OVERLAY-OK $n $sum"
"""
        out=command('ultra-entrar /usr/bin/bash -c '+shlex.quote(pack),1200)
        print(out[-2400:],flush=True)
        match=re.search(r'OVERLAY-OK (\d+) ([a-f0-9]{64})',out)
        if not match or received!=dict(bytes=int(match[1]),sha256=match[2]):
            raise RuntimeError('recibo del host y guest no coinciden')
        newbytes=received['bytes']

finally:
    if c:c.close()
    if q.poll() is None:q.terminate()
    try:q.wait(timeout=15)
    except subprocess.TimeoutExpired:q.kill();q.wait()
    if server:server.shutdown();server.server_close()
    serial.close();log.close()
if candidate:
    if candidate.stat().st_size!=newbytes:raise RuntimeError("tamaño inesperado")
    with candidate.open("rb") as f:digest=hashlib.file_digest(f,"sha256").hexdigest()
    import json
    (directory/"imagen.json").write_text(json.dumps(dict(bytes=candidate.stat().st_size,sha256=digest,base=opt.sha),indent=2),encoding="utf-8")
    if digest!=received["sha256"]:raise RuntimeError("SHA final distinto")
    print("IMAGEN OVERLAY",candidate,digest,flush=True)
