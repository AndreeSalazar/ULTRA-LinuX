#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Windows-only, offline WHPX validation against a synthetic ULTRA GPT disk.
No physical drives, no host network, no persistent write to the source disk.
The guest receives the checkout scripts in its disposable overlay.
"""
import argparse, base64, pathlib, re, socket, subprocess, time, shlex, os
R=pathlib.Path(__file__).resolve().parents[1]
args=argparse.ArgumentParser(description=__doc__)
args.add_argument('--base', default='build/gestion-pc/base-pc.img')
args.add_argument('--kernel', default='build/gestion-pc/ULTRA.EFI')
opts=args.parse_args()
if os.name!='nt':
 raise SystemExit('Este banco usa WHPX en Windows.')
build=(R/'build').resolve()
def image(path):
 p=(R/path).resolve()
 if not p.is_relative_to(build) or not p.is_file():
  raise SystemExit('La entrada debe ser un archivo del directorio build, no un disco fisico.')
 return p
disk=image(opts.base)
kernel=image(opts.kernel)
B=build/('oom-qemu-'+time.strftime('%Y%m%d-%H%M%S'))
B.mkdir(exist_ok=False)
Q=pathlib.Path('C:/Program Files/qemu/qemu-system-x86_64.exe')

with socket.socket() as test:
 test.bind(('127.0.0.1',0)); port=test.getsockname()[1]
log=(B/'qemu.log').open('wb')
q=subprocess.Popen([str(Q),'-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','3072',
 '-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
 '-vga','virtio','-nic','none','-display','none','-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on',
 '-monitor','none'],stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW)
c=None; transcript=(B/'serial.log').open('wb'); pending=b''; seq=0
def read_until(regex, timeout=60):
 global pending
 end=time.monotonic()+timeout
 while time.monotonic()<end:
  match=re.search(regex,pending)
  if match:
   out=pending[:match.start()];pending=pending[match.end():]
   return out,match
  if q.poll() is not None: raise RuntimeError('QEMU exited '+str(q.returncode))
  try:
   data=c.recv(16384)
   if not data:raise RuntimeError('EOF serial')
   transcript.write(data);transcript.flush();pending+=data
  except socket.timeout:pass
 raise TimeoutError(f'Esperando {regex!r}; tail={pending[-500:]!r}')
def command(line,timeout=30):
 global seq
 seq+=1
 c.sendall((line+f"; printf '\\nULTRABANCO-{seq}:%s\\n' \"$?\"\n").encode())
 out,m=read_until(fr'\r?\nULTRABANCO-{seq}:(\d+)\r?\n'.encode(),timeout)
 if int(m[1]):raise RuntimeError(f'Comando {seq}: RC {m[1].decode()}\\n'+out.decode(errors='replace')[-1800:])
 return out.decode(errors='replace')
def put(src,dest):
 data=base64.b64encode(src.read_bytes()).decode()
 command(f': > {dest}.b64')
 for i in range(0,len(data),384):command(f"printf '%s' '{data[i:i+384]}' >> {dest}.b64")
 command(f'busybox base64 -d {dest}.b64 > {dest} && chmod 755 {dest}')
try:
 for _ in range(80):
  try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
  except OSError:
   if q.poll() is not None:raise RuntimeError('QEMU exited '+str(q.returncode))
   time.sleep(.25)
 else:raise RuntimeError('no serial')
 c.settimeout(.5)
 read_until(b'ultra:~#',90)
 print('BOOT OK',flush=True)
 command('stty -echo')
 command('test -x /arch/usr/bin/python && test -d /arch/usr/local/libexec && test -d /arch/usr/local/bin')
 for name in ('ultra-preparar-limites','ultra-informe-gpu','ultra-salud'):
  put(R/'src/rootfs/bin'/name,'/arch/usr/local/libexec/'+name)
 for name in ('ultra','ultra-oom','ultra-latencia','ultra-modo-juego'):
  put(R/'src/rootfs/bin'/name,'/arch/usr/local/bin/'+name)
 put(R/'scripts/banco_limites.py','/arch/tmp/limites.py')
 print('PATCHES LOADED',flush=True)
 out=command('ultra-entrar /usr/bin/bash /usr/local/libexec/ultra-preparar-limites')
 print(out[-2000:],flush=True)
 payload='printf "%s\\n" "$$" > /sys/fs/cgroup/ultra-usuario/escritorio/cgroup.procs; exec /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs --bounding-set=-all --inh-caps=-all --ambient-caps=-all /usr/bin/env HOME=/home/ultra /usr/bin/python /tmp/limites.py'
 out=command('ultra-entrar /usr/bin/bash -c '+shlex.quote(payload),60)
 print(out[-3000:],flush=True)
 assert 'LIMITES-FIN-OK' in out and 'LIMITES-RAM-OOM-OK' in out
 out=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/local/bin/ultra oom')
 print(out[-2200:],flush=True)
 assert 'memory.high=max' in out and 'oom_kill=1' in out
 out=command("ultra-entrar /usr/bin/bash -c 'ultra latencia 10 > /tmp/latencia.jsonl; /usr/bin/python -c \"import json; rows=[json.loads(s) for s in open(\\\"/tmp/latencia.jsonl\\\")]; assert len(rows)>60; assert any(r.get(\\\"cpu\\\") for r in rows[1:]); print(\\\"LATENCIA-REAL\\\",len(rows)-1)\"'",30)
 print(out[-2000:],flush=True)
 assert 'LATENCIA-REAL' in out
 print('QEMU VALIDADO',flush=True)
finally:
 if c:
  try:c.sendall(b'poweroff\n');q.wait(timeout=10)
  except (OSError,subprocess.TimeoutExpired):pass
  c.close()
 if q.poll() is None:q.terminate();q.wait(timeout=10)
 transcript.close();log.close()
