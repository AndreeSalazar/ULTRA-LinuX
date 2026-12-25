#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Read-only A/B desktop audit in disposable QEMU snapshots.
A guest overlay can disable the RED cursor helper or load specific native
auxiliaries. No real disk, source image or user configuration is modified.
"""
import argparse, pathlib, subprocess, socket, time, re, shlex, json, hashlib, struct
R=pathlib.Path(__file__).resolve().parents[1];BUILD=(R/'build').resolve()
parser=argparse.ArgumentParser();parser.add_argument('--base',required=True);parser.add_argument('--sha',required=True);parser.add_argument('--variant',choices=('normal','sin-puntero','optimizado'),required=True);parser.add_argument('--cold',action='store_true',help='Verificar SHA desde el host, sin llenar los buffers de la VM.')
parser.add_argument('--bundle',help='Tar local de auxiliares para el overlay desechable de la VM.')
opt=parser.parse_args();disk=(R/opt.base).resolve();kernel=(BUILD/'gestion-pc/ULTRA.EFI').resolve()
if not disk.is_relative_to(BUILD) or not disk.is_file():raise SystemExit('Solo discos sintéticos build/')
if not re.fullmatch('[a-f0-9]{64}',opt.sha):raise SystemExit('SHA inválido')
if opt.cold:
 # The synthetic GPT has a single EROFS partition followed by disposable ULTRA-DATOS.
 # Verify the EROFS bytes on the host, never read the full block device in the guest.
 with disk.open('rb') as f:
  f.seek(512);header=f.read(512);assert header[:8]==b'EFI PART'
  table=struct.unpack_from('<Q',header,72)[0];f.seek(table*512);entry=f.read(128)
  first,last=struct.unpack_from('<QQ',entry,32);assert first==2048 and last>=first
  size=(last-first+1)*512;assert size<4*1024**3
  f.seek(first*512+1024);assert f.read(4)==struct.pack('<I',0xe0f5e1e2)
  f.seek(first*512);digest=hashlib.sha256();remain=size
  while remain:
   chunk=f.read(min(remain,4*1024**2));assert chunk;remain-=len(chunk);digest.update(chunk)
  assert digest.hexdigest()==opt.sha
 print('SHA HOST VERIFIED',flush=True)
bundle=(R/opt.bundle).resolve() if opt.bundle else None
if opt.variant=='optimizado':
 if not bundle or not bundle.is_relative_to(BUILD) or not bundle.is_file():raise SystemExit('Tar de build requerido')
else:
 if bundle:raise SystemExit('El tar requiere variante optimizado')
B=BUILD/('auditoria-ram-'+opt.variant+('-frio' if opt.cold else '')+'-'+time.strftime('%Y%m%d-%H%M%S'));B.mkdir()
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
Q=pathlib.Path('C:/Program Files/qemu/qemu-system-x86_64.exe')
log=(B/'qemu.log').open('wb');trace=(B/'serial.log').open('wb')
q=subprocess.Popen([str(Q),'-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','4096','-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',*(['-drive',f'file={bundle},format=raw,if=virtio,readonly=on'] if bundle else []),'-vga','virtio','-nic','user,restrict=on,model=virtio-net-pci','-display','none','-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW)
seq=0;pending=b'';c=None
def read_until(regex,timeout=60):
 global pending
 end=time.monotonic()+timeout
 while time.monotonic()<end:
  m=re.search(regex,pending)
  if m:out=pending[:m.start()];pending=pending[m.end():];return out,m
  if q.poll() is not None:raise RuntimeError('QEMU exited '+str(q.returncode))
  try:
   data=c.recv(65536)
   if not data:raise RuntimeError('EOF')
   trace.write(data);trace.flush();pending+=data
  except socket.timeout:pass
 raise TimeoutError(f'Waiting {regex}: {pending[-300:]!r}')
def command(line,timeout=60):
 global seq
 seq+=1
 c.sendall((line+f"; printf '\\nULTRAAUDIT-{seq}:%s\\n' \"$?\"\n").encode())
 out,m=read_until(fr'\r?\nULTRAAUDIT-{seq}:(\d+)\r?\n'.encode(),timeout)
 if int(m[1]):raise RuntimeError(f'RC {m[1].decode()}: {out.decode(errors="replace")[-1000:]}')
 return out.decode(errors='replace')
# No raw argv in result. For synthetic guest only, resolve known ULTRA script
# names when comm is Python, which otherwise conceals the resident service.
probe=r'''import pathlib,json,os,re,time
p=pathlib.Path('/proc')
keys=('MemTotal','MemAvailable','MemFree','Cached','Buffers','SReclaimable','Slab','Shmem','AnonPages','KernelStack','PageTables','SwapTotal','SwapFree')
mem={}
for line in (p/'meminfo').read_text().splitlines():
 k,_,v=line.partition(':')
 if k in keys:mem[k]=int(v.split()[0])
rows=[]
for d in p.iterdir():
 if not d.name.isdigit() or int(d.name)==os.getpid():continue
 try:
  name=(d/'comm').read_text().strip()[:80]
  if name.startswith('python') or name.startswith('ultra-') or name in ('bash','sh','dash'):
   argv=(d/'cmdline').read_bytes().split(b'\0',4)[:3]
   for a in argv:
    if a.startswith((b'/usr/local/bin/ultra-',b'/usr/local/libexec/ultra-')):
     b=a.rsplit(b'/',1)[-1]
     if re.fullmatch(rb'ultra-[a-z0-9_-]+(?:\.py)?',b):name=b.decode();break
  fields=(d/'stat').read_text().rsplit(')',1)[1].strip().split()
  tick=int(fields[11])+int(fields[12]);start=int(fields[19])
  v={}
  for line in (d/'smaps_rollup').read_text().splitlines():
   k,_,val=line.partition(':')
   if k in ('Pss','Rss','Pss_Anon','Pss_File','Pss_Shmem','SwapPss'):v[k]=int(val.split()[0])
  try:
   io=(d/'io').read_text().splitlines();v['wchar']=next(int(x.split()[1]) for x in io if x.startswith('wchar:'));v['write_bytes']=next(int(x.split()[1]) for x in io if x.startswith('write_bytes:'))
  except (OSError,ValueError,StopIteration):pass
  if 'Pss' in v:rows.append({'pid':int(d.name),'name':name,'start':start,'ticks':tick,**v})
 except (OSError,ValueError,IndexError):pass
print('RAM-JSON '+json.dumps({'time':time.monotonic(),'hz':os.sysconf('SC_CLK_TCK'),'mem_kib':mem,'rows':rows}))
'''
def summarize(s,prior=None):
 groups={}; old={(x['pid'],x['start']):x for x in prior['rows']} if prior else {}
 for r in s['rows']:
  a=groups.setdefault(r['name'],{'n':0,'pss_mib':0,'anon_mib':0,'file_mib':0,'shmem_mib':0,'rss_mib':0,'cpu_pct':0,'write_kib_s':0})
  a['n']+=1
  for k,t in [('Pss','pss_mib'),('Pss_Anon','anon_mib'),('Pss_File','file_mib'),('Pss_Shmem','shmem_mib'),('Rss','rss_mib')]:a[t]+=r.get(k,0)/1024
  key=(r['pid'],r['start'])
  if prior and key in old:
   dt=s['time']-prior['time'];a['cpu_pct']+=max(0,r['ticks']-old[key]['ticks'])/s['hz']/dt*100
   if 'wchar' in r and 'wchar' in old[key]:a['write_kib_s']+=max(0,r['wchar']-old[key]['wchar'])/1024/dt
 rows=sorted(({'name':k,**{x:round(y,2) for x,y in v.items()}} for k,v in groups.items()),key=lambda r:r['pss_mib'],reverse=True)
 return {'used_estimate_mib':round((s['mem_kib']['MemTotal']-s['mem_kib']['MemAvailable'])/1024,2),'total_pss_mib':round(sum(x['Pss'] for x in s['rows'])/1024,2),'mem_mib':{k:round(v/1024,2) for k,v in s['mem_kib'].items()},'groups':rows}
snapshots=[]
def snapshot(label):
 out=command('ultra-entrar /usr/bin/python -c '+shlex.quote(probe),60)
 m=re.search(r'RAM-JSON (.+)',out);assert m,out
 data=json.loads(m[1]);summary=summarize(data,snapshots[-1]['raw'] if snapshots else None);snapshots.append({'label':label,'raw':data,'summary':summary})
 (B/'audit.json').write_text(json.dumps(snapshots,indent=2),encoding='utf-8')
 print(label,json.dumps({'used_estimate_mib':summary['used_estimate_mib'],'pss_mib':summary['total_pss_mib'],'top':summary['groups'][:22]},ensure_ascii=False),flush=True)
 return summary
try:
 for _ in range(100):
  try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
  except OSError:
   if q.poll() is not None:raise RuntimeError('QEMU no arrancó')
   time.sleep(.25)
 else:raise RuntimeError('No serial')
 c.settimeout(.5);read_until(b'ultra:~#',100);command('stty -echo')
 if not opt.cold:
  out=command('ultra-entrar /usr/bin/sha256sum /dev/vda1',90);assert opt.sha in out,out
 print('BOOT SHA OK',opt.variant,flush=True)
 if bundle:
  command("ultra-entrar /usr/bin/tar -xf /dev/vdb --exclude='tmp/*' -C /",60)
  print('OVERLAY AUXILIARES OK',flush=True)
  command('ultra-entrar /usr/bin/bash -c '+shlex.quote('test -x /usr/local/libexec/ultra-medir-sesion-rust && test -x /usr/local/bin/ultra-usb-watch && test -x /usr/local/bin/ultra-portapapeles-vigilar && test -x /usr/local/bin/ultra-espacio-vigilar'))
 if opt.variant=='sin-puntero':
  patch="""from pathlib import Path
p=Path('/usr/local/libexec/ultra-iniciar-escritorio')
s=p.read_text()
needle='ultra-puntero-red >> "$XDG_RUNTIME_DIR/ultra-puntero-red.log" 2>&1 &'
assert s.count(needle)==1
p.write_text(s.replace(needle, ': # auditoria temporal sin iniciar helper de cursor'))
"""
  command('ultra-entrar /usr/bin/python -c '+shlex.quote(patch))
 command("ultra-escritorio --hyprland --software >/tmp/auditoria-ram.log 2>&1 & true")
 for _ in range(60):
  out=command('pidof waybar || true')
  if re.search(r'\b[0-9]+\b',out.replace('ultra:~#','')):break
  time.sleep(.5)
 else:raise RuntimeError('Waybar ausente')
 hypr='ultra-entrar /usr/bin/env XDG_RUNTIME_DIR=/run/user/1000 /usr/bin/hyprctl -i 0 '
 time.sleep(15);snapshot('reposo-15s')
 time.sleep(30);final=snapshot('reposo-45s')
 if bundle:
  command("ultra-entrar /usr/bin/tar -xf /dev/vdb -C / --wildcards 'tmp/*'",60)
  print(command('ultra-entrar /usr/bin/bash -c '+shlex.quote('for x in /tmp/ultra-*-tests; do test -x "$x" && "$x" || exit; done'),60),flush=True)
  for native in ('ultra-medir-sesion-rust','ultra-usb-watch','ultra-portapapeles-vigilar','ultra-espacio-vigilar'):
   assert any(x['name']==native for x in final['groups']), 'No vive '+native
  out=command("ultra-entrar /usr/bin/bash -c "+shlex.quote("/usr/local/libexec/ultra-medir-sesion software --once"),30)
  for label in ('ULTRA MEDICION v1','RAM total_kB=','CPU_contadores ','UID1000 procesos=','GPU NA','fin_medicion muestras=1'):
   assert label in out,label
  print('MEDICION-REAL-OK',flush=True)
  command("ultra-entrar /usr/bin/bash -c "+shlex.quote("set +e; /usr/local/libexec/ultra-medir-sesion invalido; test $? -eq 2 && { setpriv --reuid=1000 --regid=1000 --clear-groups /usr/local/libexec/ultra-medir-sesion software --once; test $? -eq 1; }"))
  print(command("ultra-entrar /usr/bin/python -B /tmp/aux-pruebas/scripts/probar_usb.py",60),flush=True)
  print(command("ultra-entrar /usr/bin/python -B /tmp/aux-pruebas/scripts/probar_espacio.py",60),flush=True)
  user="ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/env HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 "
  print(command(user+"/usr/bin/python -B /tmp/probar_portapapeles_vigilar.py",45),flush=True)
  test='export WAYLAND_DISPLAY=$(basename "$(find /run/user/1000 -maxdepth 1 -type s -name "wayland-*" | head -1)"); python -B /tmp/probar_portapapeles_instalado.py'
  print(command(user+"/usr/bin/bash -c "+shlex.quote(test),60),flush=True)
  print(command(user+"/usr/local/bin/ultra-espacio-vigilar --comprobar",10),flush=True)
  print('AUXILIARES FUNCIONALES OK',flush=True)
 if opt.variant=='sin-puntero':
  action='hl.dsp.exec_cmd("env GDK_BACKEND=x11 thunar /tmp")'
  command(hypr+'dispatch '+shlex.quote(action))
  for _ in range(35):
   out=command(hypr+'-j clients 2>/dev/null || true')
   try:
    clients=json.loads(out[out.index('['):out.rindex(']')+1])
    if any(r.get('xwayland') is True and 'thunar' in str(r.get('class','')).lower() for r in clients):break
   except (ValueError,TypeError):pass
   time.sleep(.4)
  else:raise RuntimeError('No se confirmó cliente X11 real')
  time.sleep(4);snapshot('cliente-X11-real')
  command(hypr+'dispatch '+shlex.quote('hl.dsp.window.close()'))
  time.sleep(10);snapshot('cliente-X11-cerrado')
 print('AUDITORIA COMPLETA',B,flush=True)
finally:
 if c:c.close()
 q.terminate()
 try:q.wait(timeout=15)
 except subprocess.TimeoutExpired:q.kill();q.wait()
 trace.close();log.close()