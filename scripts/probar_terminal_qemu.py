#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Headless terminal and clipboard test on an isolated synthetic disk.
Only an explicit local bundle and the official Arch package archive are used.
"""
import argparse, base64, pathlib, re, socket, subprocess, time, shlex, os, struct, uuid, zlib, hashlib
R=pathlib.Path(__file__).resolve().parents[1]
args=argparse.ArgumentParser(description=__doc__)
args.add_argument('--base', default='build/gestion-pc/base-pc.img')
args.add_argument('--erofs', help='Construye un disco GPT sintetico desde la imagen EROFS de build.')
args.add_argument('--ram', action='store_true',help='Valida el analizador RAM Rust y ausencia de vigilante de fondos en reposo.')
args.add_argument('--expected-base-sha',help='SHA-256 autorizado de una base EROFS ya validada.')
args.add_argument('--archivos', action='store_true',help='Valida ULTRA Archivos con motor Rust, en VM desechable.')
args.add_argument('--explorer', action='store_true',help='Prueba el explorador COSMIC y Thunar en el mismo escritorio aislado.')
args.add_argument('--auxiliares',action='store_true',help='Integra los cuatro auxiliares nativos de bajo consumo.')
args.add_argument('--io',action='store_true',help='Valida los perfiles de E/S SATA y telemetría extendida.')
args.add_argument('--package', action='store_true', help='Reempaqueta tras superar pruebas en un disco desechable nuevo.')
args.add_argument('--installed',action='store_true',help='Prueba imagen empaquetada sin sobrescribir scripts instalados.')
args.add_argument('--kernel', default='build/gestion-pc/ULTRA.EFI')
opts=args.parse_args()
if opts.package and opts.installed:args.error('--package y --installed son excluyentes')
if os.name!='nt':
 raise SystemExit('Este banco usa WHPX en Windows.')
build=(R/'build').resolve()
def image(path):
 p=(R/path).resolve()
 if not p.is_relative_to(build) or not p.is_file():
  raise SystemExit('La entrada debe ser un archivo del directorio build, no un disco fisico.')
 return p
kernel=image(opts.kernel)
B=build/(('archivos-qemu-' if opts.archivos else 'explorer-qemu-' if opts.explorer else 'terminal-qemu-')+time.strftime('%Y%m%d-%H%M%S'))
B.mkdir(exist_ok=False)

def gpt_from_erofs(source, dest):
 # Synthetic Linux data partition; never read or write a physical drive.
 with source.open('rb') as f:
  f.seek(1024)
  if f.read(4)!=struct.pack('<I',0xe0f5e1e2):
   raise ValueError('La entrada no tiene la firma EROFS.')
 size=source.stat().st_size
 if not 0<size<4*1024**3: raise ValueError('EROFS fuera del limite FAT32.')
 sectors=(size+511)//512
 data_at=((2048+sectors+2047)//2048)*2048
 total=data_at+131072+34
 entries=bytearray(16384)
 linux=uuid.UUID('0fc63daf-8483-4772-8e79-3d69d8477de4').bytes_le
 disk_id=uuid.uuid4().bytes_le
 for i,first,last,label in ((0,2048,2048+sectors-1,'ULTRA-SISTEMA-A'),(1,data_at,total-34,'ULTRA-DATOS')):
  offset=i*128
  entries[offset:offset+16]=linux
  entries[offset+16:offset+32]=uuid.uuid4().bytes_le
  struct.pack_into('<QQ',entries,offset+32,first,last)
  name=label.encode('utf-16-le')
  entries[offset+56:offset+56+len(name)]=name
 with dest.open('xb') as out, source.open('rb') as src:
  out.truncate(total*512)
  mbr=bytearray(512);mbr[450]=0xee
  struct.pack_into('<II',mbr,454,1,total-1)
  struct.pack_into('<H',mbr,510,0xaa55);out.write(mbr)
  for here,other,table in ((1,total-1,2),(total-1,1,total-33)):
   h=bytearray(512);h[:8]=b'EFI PART'
   struct.pack_into('<II',h,8,0x10000,92)
   struct.pack_into('<QQQQ',h,24,here,other,34,total-34)
   h[56:72]=disk_id
   struct.pack_into('<QIII',h,72,table,128,128,zlib.crc32(entries))
   struct.pack_into('<I',h,16,zlib.crc32(h[:92]))
   out.seek(here*512);out.write(h)
   out.seek(table*512);out.write(entries)
  out.seek(2048*512)
  while chunk:=src.read(4*1024*1024):out.write(chunk)
 return dest

disk=gpt_from_erofs(image(opts.erofs), B/'prueba-gpt.img') if opts.erofs else image(opts.base)
Q=pathlib.Path('C:/Program Files/qemu/qemu-system-x86_64.exe')

with socket.socket() as test:
 test.bind(('127.0.0.1',0)); port=test.getsockname()[1]
with socket.socket() as test:
 test.bind(('127.0.0.1',0));monport=test.getsockname()[1]
with socket.socket() as test:
 test.bind(('127.0.0.1',0));qmpport=test.getsockname()[1]
import tarfile, threading, http.server, json
files={
 'usr/local/bin/ultra-terminal': R/'build/terminal-rust/ultra-terminal',
 'tmp/terminal-tests-linux': R/'build/terminal-rust/terminal-tests-linux',
 'tmp/paquetes.py': R/'build/gestion-pc/paquetes.py',
 'tmp/retirar-foot.py': R/'src/rootfs/terminal-rust/retirar-foot.py',
 'tmp/probar_terminal_acento.py': R/'scripts/probar_terminal_acento.py',
}
for name in ('ultra-centro','ultra-ambiente','ultra-aplicaciones','ultra-bibliotecas.py','ultra-energia','ultra-graficos','ultra-hud','ultra-juegos','ultra-super','ultra-tarjetas','ultra-personalizar','ultra-tema'):
 location='usr/local/libexec' if name=='ultra-bibliotecas.py' else 'usr/local/bin'
 files[location+'/'+name]=R/'src/rootfs/bin'/name
files['usr/local/libexec/ultra-iniciar-escritorio']=R/'src/rootfs/bin/ultra-iniciar-escritorio'
for name in ('ultra-menu','ultra-cliente'):
 files['usr/local/libexec/'+name]=R/'src/rootfs/bin'/name
for name in ('alacritty.toml','terminal-bashrc','hyprland.lua','waybar.jsonc','waybar.css','fuzzel.ini','mako.conf','gtk.css','gtk-settings.ini','centro.css','wallpaper-grafito.png','atajos.tsv','AYUDA.txt','MangoHud.conf','ultra-actualizar.desktop'):
 files['etc/ultra/'+name]=R/'src/rootfs/desktop'/name
files['usr/share/applications/ultra-actualizar.desktop']=R/'src/rootfs/desktop/ultra-actualizar.desktop'
for name in ('probar_super.py','probar-menu-categorias.py','probar_tarjetas.py','probar_centro.py'):
 files['tmp/terminal-pruebas/scripts/'+name]=R/'scripts'/name
for name in ('ultra-centro','ultra-super','ultra-ambiente','ultra-tarjetas','ultra_termica.py'):
 files['tmp/terminal-pruebas/src/rootfs/bin/'+name]=R/'src/rootfs/bin'/name
files['tmp/terminal-pruebas/src/rootfs/desktop/hyprland.lua']=R/'src/rootfs/desktop/hyprland.lua'
files['tmp/terminal-pruebas/src/rootfs/desktop/eww.yuck']=R/'src/rootfs/desktop/eww.yuck'
if opts.archivos:
 files['usr/local/bin/ultra-archivos']=R/'src/rootfs/bin/ultra-archivos'
 files['usr/local/bin/ultra-archivos-motor']=R/'build/archivos-rust/ultra-archivos-motor'
 files['tmp/archivos-tests-linux']=R/'build/archivos-rust/pruebas-linux'
 files['etc/ultra/archivos.css']=R/'src/rootfs/desktop/archivos.css'
 files['usr/share/applications/ultra-archivos.desktop']=R/'src/rootfs/desktop/ultra-archivos.desktop'
 files['usr/share/applications/hyprland-mimeapps.list']=R/'src/rootfs/desktop/hyprland-mimeapps.list'
 files['etc/ultra/hyprland-mimeapps.list']=R/'src/rootfs/desktop/hyprland-mimeapps.list'
 for name in ('ultra-buscar-archivos','ultra-captura','ultra-diagnostico-juego','ultra-discos','ultra-espacio','ultra-incidente','ultra-personal','ultra-usb','ultra-windows'):
  files['usr/local/bin/'+name]=R/'src/rootfs/bin'/name
 files['usr/local/libexec/ultra-personal']=R/'src/rootfs/bin/ultra-personal'
if opts.ram:
 files['usr/local/bin/ultra']=R/'src/rootfs/bin/ultra'
 files['usr/local/bin/ultra-ram']=R/'build/ram-rust/ultra-ram'
 files['tmp/ram-tests-linux']=R/'build/ram-rust/pruebas-linux'

if opts.auxiliares:
 for crate,exe,location,wrapper in [
  ('medicion-rust','ultra-medir-sesion-rust','libexec','ultra-medir-sesion'),
  ('usb-rust','ultra-usb-watch','bin','ultra-usb'),
  ('portapapeles-rust','ultra-portapapeles-vigilar','bin','ultra-portapapeles'),
  ('espacio-rust','ultra-espacio-vigilar','bin','ultra-espacio')]:
  files[f'usr/local/{location}/{exe}']=R/'build'/crate/exe
  files[f'usr/local/{location}/{wrapper}']=R/'src/rootfs/bin'/wrapper
if opts.io:
 for name in ('ultra','ultra-io-perfil','ultra-latencia','ultra-modo-juego'):
  files['usr/local/bin/'+name]=R/'src/rootfs/bin'/name
  files['tmp/ultra-io-pruebas/src/rootfs/bin/'+name]=R/'src/rootfs/bin'/name
 for name in ('probar_io_perfil.py','probar_latencia.py'):
  files['tmp/ultra-io-pruebas/scripts/'+name]=R/'scripts'/name
bundle=B/'terminal.tar'
with tarfile.open(bundle,'w') as tar:
 for dst,src in files.items():
  info=tar.gettarinfo(str(src),dst)
  assert info.isreg()
  info.uid=0;info.gid=0;info.uname='root';info.gname='root'
  info.mode=0o755 if dst.startswith('usr/local/') or dst in ('tmp/terminal-tests-linux','tmp/archivos-tests-linux','tmp/ram-tests-linux') else 0o644
  with src.open('rb') as f:tar.addfile(info,f)
class Handler(http.server.BaseHTTPRequestHandler):
 def do_GET(self):
  if self.path!='/terminal.tar':
   self.send_error(404);return
  self.send_response(200);self.send_header('Content-Length',str(bundle.stat().st_size));self.end_headers()
  with bundle.open('rb') as f:
   import shutil
   shutil.copyfileobj(f,self.wfile)
 def log_message(self,*a):pass
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
httpport=server.server_port
extra_drives=[]
if opts.package:
 stage=B/'etapa.qcow2'; output=B/'salida.raw'
 subprocess.run([str(Q.parent/'qemu-img.exe'),'create','-f','qcow2',str(stage),'24G'],check=True,creationflags=subprocess.CREATE_NO_WINDOW)
 with output.open('xb') as f:f.truncate(4*1024**3)
 extra_drives=['-drive',f'file={stage},format=qcow2,if=virtio','-drive',f'file={output},format=raw,if=virtio']
log=(B/'qemu.log').open('wb')
q=subprocess.Popen([str(Q),'-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','4096',
 '-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
 *extra_drives,'-vga','virtio','-nic','user,model=virtio-net-pci','-display','none','-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on',
 '-monitor',f'tcp:127.0.0.1:{monport},server=on,wait=off','-qmp',f'tcp:127.0.0.1:{qmpport},server=on,wait=off','-device','qemu-xhci,id=xhci','-device','usb-tablet,bus=xhci.0'],stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW)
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
 network='for p in /sys/class/net/*; do iface=${p##*/}; [ "$iface" = lo ] && continue; ip link set "$iface" up; ip addr add 10.0.2.15/24 dev "$iface"; ip route replace default via 10.0.2.2; break; done; echo nameserver 10.0.2.3 > /etc/resolv.conf'
 command('ultra-entrar /usr/bin/bash -c '+shlex.quote(network))
 command(f'ultra-entrar /usr/bin/curl -fsS http://10.0.2.2:{httpport}/terminal.tar -o /tmp/terminal.tar',45)
 if opts.installed:
  command('ultra-entrar /usr/bin/tar -xf /tmp/terminal.tar -C / --wildcards "tmp/*"')
  for dst,src in files.items():
   if not dst.startswith('tmp/'):
    assert hashlib.sha256(src.read_bytes()).hexdigest() in command('busybox sha256sum /arch/'+dst),dst
  print('TERMINAL INSTALLED SHA OK',flush=True)
 else:
  command('ultra-entrar /usr/bin/tar -xf /tmp/terminal.tar -C /')
  command("ultra-entrar /usr/bin/bash -c 'test -x /usr/bin/alacritty'")
  print(command("ultra-entrar /usr/bin/bash -c 'touch /run/ultra-terminal-laboratorio; python /tmp/retirar-foot.py /'",60),flush=True)
 if not opts.installed:
  print(command("ultra-entrar /usr/bin/bash -c 'python -c \"import gi; gi.require_version(\\\"Gtk\\\",\\\"3.0\\\"); from gi.repository import Gtk\" || python /tmp/paquetes.py / python-gobject'",240),flush=True)
 command("ultra-entrar /usr/bin/python -c 'import gi; gi.require_version(\"Gtk\",\"3.0\"); from gi.repository import Gtk'")
 command("ultra-entrar /usr/bin/bash -c 'test ! -e /usr/bin/foot; test $(readlink /usr/local/bin/foot) = ultra-terminal'")
 print('FOOT-AUSENTE',flush=True)
 if opts.io:
  for test in ('probar_io_perfil.py','probar_latencia.py'):
   print(command('ultra-entrar /usr/bin/python -B /tmp/ultra-io-pruebas/scripts/'+test,60),flush=True)
  checks='set +e; /usr/local/bin/ultra io estado; test $? -eq 1 || exit 1; setpriv --reuid=1000 --regid=1000 --clear-groups /usr/local/bin/ultra io probar kyber 30; test $? -eq 1'
  print(command('ultra-entrar /usr/bin/bash -c '+shlex.quote(checks),30),flush=True)
  sample='ultra latencia 10 >/tmp/io-capture.jsonl && ultra latencia analizar /tmp/io-capture.jsonl'
  out=command('ultra-entrar /usr/bin/bash -c '+shlex.quote(sample),40)
  for field in ('dirty_kib','writeback_kib','avg_queue'):assert field in out,field
  print('IO-INSTALADO-REAL-OK',flush=True)

 print(command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/python /tmp/probar_terminal_acento.py',30),flush=True)
 out=command("ultra-entrar /usr/bin/bash -c '/tmp/terminal-tests-linux; /usr/bin/alacritty --version; /usr/local/bin/ultra-terminal --help; ldd /usr/bin/alacritty' ",60)
 print(out[-4000:],flush=True)
 assert '10 passed' in out and 'not found' not in out and 'alacritty ' in out.lower()
 print(command("ultra-entrar /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar_super.py",60),flush=True)
 print(command("ultra-entrar /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar_centro.py",60),flush=True)
 print(command("ultra-entrar /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar-menu-categorias.py /tmp/terminal-pruebas/src/rootfs/bin/ultra-ambiente",60),flush=True)
 print(command("ultra-entrar /usr/bin/env PYTHONPATH=/tmp/terminal-pruebas/src/rootfs/bin /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar_tarjetas.py",80),flush=True)
 if opts.ram:
  out=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /tmp/ram-tests-linux',60)
  assert '3 passed' in out,out
  print(out,flush=True)
 if opts.archivos:
  out=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /tmp/archivos-tests-linux',60)
  assert '6 passed' in out,out
  print(out,flush=True)
 if opts.explorer:
  if not opts.installed:
   print(command('ultra-entrar /usr/bin/python /tmp/paquetes.py / cosmic-files',420),flush=True)
  out=command('ultra-entrar /usr/bin/ldd /usr/bin/cosmic-files')
  assert 'not found' not in out,out
  print('COSMIC-LDD-OK',flush=True)
 mon=socket.create_connection(('127.0.0.1',monport),timeout=5)
 mon.settimeout(.5)
 command("ultra-escritorio --hyprland --software >/tmp/terminal-escritorio.log 2>&1 & true")
 hypr='ultra-entrar /usr/bin/env XDG_RUNTIME_DIR=/run/user/1000 /usr/bin/hyprctl -i 0 '
 def clients():
  try:
   out=command(hypr+'-j clients 2>/dev/null || true')
   start=out.find('[');end=out.rfind(']')
   return json.loads(out[start:end+1]) if start>=0 and end>=start else []
  except (ValueError,RuntimeError):return []
 for _ in range(50):
  out=command('pidof waybar || true')
  if re.search(r'\b[0-9]+\b',out.replace('ultra:~#','')):break
  time.sleep(.5)
 else:raise RuntimeError('Waybar missing')
 time.sleep(2)
 assert not any('alacritty' in str(r.get('class','')).lower() for r in clients()), 'El escritorio no debe abrir terminal automaticamente'
 mon.sendall(('screendump '+str(B/'escritorio-grafito.ppm').replace('\\','/')+'\n').encode());time.sleep(.5)
 command("ultra-entrar /usr/bin/bash -c 'pgrep -af swaybg | grep wallpaper-grafito.png'")

 if opts.explorer or opts.archivos:
  if opts.archivos:
   # Read-only, synthetic VM telemetry. PSS apportions shared pages; report
   # kernel/cache counters separately and retain no command-line arguments.
   telemetry='''\nimport pathlib,json,collections,os
p=pathlib.Path('/proc')
mem={}
for line in (p/'meminfo').read_text().splitlines():
 k,_,v=line.partition(':')
 if k in ('MemTotal','MemAvailable','MemFree','Cached','Buffers','SReclaimable','Slab','Shmem','AnonPages','KernelStack','PageTables'):
  mem[k]=int(v.split()[0])
groups=collections.defaultdict(lambda:[0,0])
for d in p.iterdir():
 if not d.name.isdigit() or int(d.name)==os.getpid():continue
 try:
  name=(d/'comm').read_text().strip()[:80]
  lines=(d/'smaps_rollup').read_text().splitlines()
  val=next(int(x.split()[1]) for x in lines if x.startswith('Pss:'))
  groups[name][0]+=val;groups[name][1]+=1
 except (OSError, StopIteration, ValueError):pass
print('RAM-JSON '+json.dumps({'mem_kib':mem,'pss_total_kib':sum(v[0] for v in groups.values()),'top':sorted([(k,*v) for k,v in groups.items()],key=lambda r:r[1],reverse=True)[:20]}))
'''
   def ram_snapshot(tag):
    result=command('ultra-entrar /usr/bin/python -c '+shlex.quote(telemetry),60)
    match=re.search(r'RAM-JSON (.+)',result);assert match,result
    data=json.loads(match[1]);(B/('ram-'+tag+'.json')).write_text(json.dumps(data,indent=2),encoding='utf-8')
    print('RAM-'+tag,json.dumps(data),flush=True)
   time.sleep(3);ram_snapshot('reposo')
   if opts.ram:
    data=json.loads((B/'ram-reposo.json').read_text())
    assert not any(name.startswith('ultra-personali') for name,_,_ in data['top']), 'vigilante de fondo no debe seguir en reposo'
    out=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/local/bin/ultra ram')
    assert 'ULTRA / RAM' in out and 'PSS accesible total' in out
    print('ULTRA-RAM-REAL\n'+out,flush=True);(B/'ultra-ram.txt').write_text(out,encoding='utf-8')
    print('FONDO-ESTATICO-SIN-VIGILANTE',flush=True)

  # Isolated guest scratch directory. No physical Windows files or guest user data.
  command("ultra-entrar /usr/bin/bash -c 'install -d -o 1000 -g 1000 /tmp/ubench /tmp/ubench/src /tmp/ubench/dst; printf ULTRA-EXPLORER-FIXTURE >/tmp/ubench/src/prueba.txt; chown 1000:1000 /tmp/ubench/src/prueba.txt'")
  def ekey(key,delay=.15):
   mon.sendall(('sendkey '+key+' 80\n').encode());time.sleep(delay)
  def shot(name):
   mon.sendall(('screendump '+str(B/name).replace('\\','/')+'\n').encode());time.sleep(.5)
  def matches_app(row, app):
   cls=str(row.get('class','')).casefold()
   return ('ultra-archivos' in cls if app=='ultra-archivos' else app.split('-')[0] in cls)
  def launch(app):
   start=time.monotonic()
   action='hl.dsp.exec_cmd("'+app+' /tmp/ubench/src")'
   command(hypr+'dispatch '+shlex.quote(action))
   for _ in range(50):
    rr=clients()
    for row in rr:
     if matches_app(row,app):
      pid=int(row['pid'])
      raw=command(f'cat /proc/{pid}/status')
      assert re.search(r'Uid:\s+1000\s+1000\s+1000\s+1000',raw)
      assert re.search(r'CapEff:\s+0+\s',raw)
      time.sleep(1.2)
      pss=command("awk '/^Pss:/{print $2}' /proc/"+str(pid)+"/smaps_rollup")
      rss=command("awk '/^VmRSS:/{print $2}' /proc/"+str(pid)+"/status")
      nums=lambda t: int(re.findall(r'(?m)^(?:ultra:~# )?\s*(\d+)\s*$',t)[-1])
      metric={'engine':app,'ready_s_approx':round(time.monotonic()-start-1.2,2),'pss_mib':round(nums(pss)/1024,2),'rss_mib':round(nums(rss)/1024,2),'class':row['class'],'pid':pid}
      print('EXPLORER-METRIC',json.dumps(metric),flush=True)
      return metric
    time.sleep(.18)
   print(command("tail -80 /tmp/terminal-escritorio.log; tail -80 /arch/run/ultra-escritorio/ultima.log 2>/dev/null || true"),flush=True)
   raise RuntimeError('No abrio '+app)
  def close(app):
   ekey('alt-f4',.3)
   for _ in range(40):
    if not any(matches_app(x,app) for x in clients()):return
    time.sleep(.2)
   raise RuntimeError('Ventana no cerro '+app)
  metrics=[]
  newapp='ultra-archivos' if opts.archivos else 'cosmic-files'
  for app in ('thunar',newapp):
   metrics.append(launch(app));shot(app+'.ppm')
   if app=='thunar':close(app)
  if opts.archivos:ram_snapshot('explorador-abierto')
  # Select synthetic file, copy, navigate by keyboard, paste.
  ekey('ctrl-a');ekey('ctrl-c');ekey('ctrl-l');ekey('ctrl-a')
  for ch in '/tmp/ubench/dst':
   ekey('slash' if ch=='/' else ch,.045)
  ekey('ret',.8);ekey('ctrl-v',1.5)
  for _ in range(20):
   out=command("ultra-entrar /usr/bin/bash -c 'test -f /tmp/ubench/dst/prueba.txt && cmp /tmp/ubench/src/prueba.txt /tmp/ubench/dst/prueba.txt && echo COPIA-OK || true'")
   if 'COPIA-OK' in out:break
   time.sleep(.3)
  else:shot('error-copia.ppm');raise RuntimeError(newapp+' no copio el archivo')
  shot('copia-archivos.ppm')
  # Rename file in disposable destination via F2, avoiding any other location.
  ekey('ctrl-a');ekey('f2',.7);shot('renombrar-dialogo.ppm')
  if opts.archivos:
   cmd="export XDG_RUNTIME_DIR=/run/user/1000; export WAYLAND_DISPLAY=$(basename $(find /run/user/1000 -maxdepth 1 -type s -name 'wayland-*' | head -1)); printf '%s' renombrado.txt | wl-copy"
   command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/bash -c '+shlex.quote(cmd))
   ekey('ctrl-a');ekey('ctrl-v',.4)
  else:
   ekey('ctrl-a')
   for ch in 'renombrado.txt':ekey('dot' if ch=='.' else ch,.05)
  shot('renombrar-nombre.ppm');ekey('ret',1.2)
  for _ in range(15):
   out=command("ultra-entrar /usr/bin/bash -c 'test -f /tmp/ubench/dst/renombrado.txt && cmp /tmp/ubench/src/prueba.txt /tmp/ubench/dst/renombrado.txt && test ! -e /tmp/ubench/dst/prueba.txt && echo RENOMBRE-OK || true'")
   if 'RENOMBRE-OK' in out:break
   time.sleep(.3)
  else:
   shot('error-renombre.ppm')
   print(command("ultra-entrar /usr/bin/ls -lab /tmp/ubench/dst; tail -100 /tmp/terminal-escritorio.log; tail -80 /arch/run/ultra-escritorio/ultima.log 2>/dev/null || true"),flush=True)
   raise RuntimeError('No renombró el archivo')
  shot('renombrado-archivos.ppm')
  close(newapp)
  if opts.archivos:
   ekey('meta_l-e',.6)
   for _ in range(40):
    if any(matches_app(r,newapp) for r in clients()):break
    time.sleep(.25)
   else:raise RuntimeError('Super+E no abre ULTRA Archivos')
   second=next(int(r['pid']) for r in clients() if matches_app(r,newapp))
   shot('super-e-archivos.ppm');close(newapp)
   for _ in range(20):
    if 'EXPLORADOR-FINALIZADO' in command('test ! -d /proc/'+str(metrics[-1]['pid'])+' && test ! -d /proc/'+str(second)+' && echo EXPLORADOR-FINALIZADO || true'):break
    time.sleep(.2)
   else:raise RuntimeError('ULTRA Archivos permanece residente')
   time.sleep(2);ram_snapshot('explorador-cerrado')
   print('SUPER-E-ULTRA-ARCHIVOS-REAL',flush=True)
   # Benchmark Rust read-only listing in a generated directory; no real files.
   bench='''import pathlib,subprocess,time,statistics,json
p=pathlib.Path('/tmp/ubench/many');p.mkdir()
for i in range(5000):(p/('archivo-%05d.txt'%i)).touch()
times=[]
for i in range(3):
 t=time.perf_counter()
 out=subprocess.check_output(['/usr/local/bin/ultra-archivos-motor','lista',str(p),'','0','0','200'])
 times.append((time.perf_counter()-t)*1000)
 assert out.splitlines()[0].startswith(b'ULTRA1\\t5000\\t') and len(out.splitlines())==201
out=subprocess.check_output(['/usr/local/bin/ultra-archivos-motor','lista',str(p),'04999','0','0','200'])
assert out.splitlines()[0].startswith(b'ULTRA1\\t1\\t')
print('PAGINA-RUST-5000 '+json.dumps({'entries':5000,'visible':200,'median_ms':round(statistics.median(times),2),'search_results':1}))
'''
   # root creates only the synthetic benchmark folder; file operations use guest UID.
   command("ultra-entrar /usr/bin/bash -c 'chown 1000:1000 /tmp/ubench'")
   sample=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/python -c '+shlex.quote(bench),80)
   print(sample,flush=True);(B/'pagina-rust.txt').write_text(sample,encoding='utf-8')

  (B/'explorador.json').write_text(json.dumps({'metrics':metrics,'copy':True,'rename':True},indent=2),encoding='utf-8')
  print(newapp.upper()+'-OPERACIONES-REALES',flush=True)
 mon.sendall(b'sendkey ctrl-alt-t 80\n')
 for _ in range(50):
  rows=clients()
  if any('alacritty' in str(r.get('class','')).lower() for r in rows):break
  time.sleep(.5)
 else:
  print(command("tail -60 /tmp/terminal-escritorio.log; tail -80 /arch/run/ultra-escritorio/ultima.log 2>/dev/null || true"),flush=True)
  raise RuntimeError('Alacritty window missing')
 time.sleep(2)
 mon.sendall(('screendump '+str(B/'bienvenida.ppm').replace('\\','/')+'\n').encode())
 time.sleep(.4)
 print('WAYLAND-ALACRITTY',[(r.get('class'),r.get('title')) for r in rows],flush=True)
 apps=[r for r in rows if 'alacritty' in str(r.get('class','')).lower()]
 assert len(apps)>=1
 for r in apps:
  pid=int(r['pid']); status=command(f'cat /proc/{pid}/status')
  assert re.search(r'Uid:\s+1000\s+1000\s+1000\s+1000',status)
  assert re.search(r'CapEff:\s+0+\s',status)
  assert re.search(r'NoNewPrivs:\s+1',status)
 # Open a controlled terminal that accepts exactly one line into a test file.
 payload="ultra-terminal --title=ULTRA-PORTAPAPELES /usr/bin/bash -c 'IFS= read -r line; printf %s \"$line\" > /tmp/terminal-paste; sleep 30'"
 code='hl.exec_cmd('+json.dumps(payload)+')'
 command(hypr+'eval '+shlex.quote(code))
 for _ in range(30):
  rows=clients()
  if any(r.get('title')=='ULTRA-PORTAPAPELES' for r in rows):break
  time.sleep(.5)
 else:raise RuntimeError('test terminal did not open')
 # Only the synthetic string is put on the guest clipboard.
 cmd="export XDG_RUNTIME_DIR=/run/user/1000; export WAYLAND_DISPLAY=$(basename $(find /run/user/1000 -maxdepth 1 -type s -name 'wayland-*' | head -1)); printf '%s' 'ULTRA-PEGA-EN-RUST-25' | wl-copy"
 command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/bash -c '+shlex.quote(cmd))
 mon.sendall(b'sendkey ctrl-shift-v 80\n');time.sleep(.5)
 mon.sendall(b'sendkey ret 80\n');time.sleep(.7)
 out=command('cat /arch/tmp/terminal-paste')
 assert 'ULTRA-PEGA-EN-RUST-25' in out
 print('PORTAPAPELES-PEGAR-OK',flush=True)
 # A second window prints a known line. Use the actual Alacritty vi-mode
 # selection keys and Ctrl+Shift+C; read only the synthetic guest clipboard.
 payload="ultra-terminal --title=ULTRA-COPIA /usr/bin/bash -c 'printf \"ULTRA-COPIA-RUST-25\\n\"; sleep 45'"
 command(hypr+'eval '+shlex.quote('hl.exec_cmd('+json.dumps(payload)+')'))
 for _ in range(30):
  rows=clients()
  if any(r.get('title')=='ULTRA-COPIA' for r in rows):break
  time.sleep(.5)
 else:raise RuntimeError('copy terminal did not open')
 address=next(r['address'] for r in rows if r.get('title')=='ULTRA-COPIA')
 assert re.fullmatch(r'0x[0-9a-fA-F]+',address)
 command(hypr+'dispatch '+shlex.quote('hl.dsp.focus({ window = '+json.dumps('address:'+address)+' })'))
 time.sleep(.6)
 focus=command(hypr+'-j activewindow')
 assert '"title": "ULTRA-COPIA"' in focus,focus
 mon.sendall(('screendump '+str(B/'antes-copia.ppm').replace('\\','/')+'\n').encode())
 # Mouse selection is what the desktop user actually uses. QMP sends
 # calibrated absolute tablet coordinates, not host mouse events.
 qmp=socket.create_connection(('127.0.0.1',qmpport),timeout=5)
 qfile=qmp.makefile('rwb')
 qfile.readline()
 def qcall(name,args=None):
  msg={'execute':name}
  if args is not None:msg['arguments']=args
  qfile.write((json.dumps(msg)+'\n').encode());qfile.flush()
  while True:
   row=json.loads(qfile.readline())
   if 'error' in row:raise RuntimeError(row['error'])
   if 'return' in row:return row['return']
 qcall('qmp_capabilities')
 current=next(r for r in rows if r.get('title')=='ULTRA-COPIA')
 x,y=current['at']
 monitors=command(hypr+'-j monitors')
 start=monitors.find('[');end=monitors.rfind(']')
 screen=json.loads(monitors[start:end+1])[0]
 assert screen['scale']==1
 width,height=screen['width'],screen['height']
 def move(px,py):
  qcall('input-send-event',{'events':[{'type':'abs','data':{'axis':'x','value':round(px*32767/(width-1))}},{'type':'abs','data':{'axis':'y','value':round(py*32767/(height-1))}}]})
 def button(down):
  qcall('input-send-event',{'events':[{'type':'btn','data':{'button':'left','down':down}}]})
 move(x+15,y+25);time.sleep(.25)
 button(True);time.sleep(.15)
 move(x+210,y+25);time.sleep(.25)
 button(False);time.sleep(.25)
 mon.sendall(('screendump '+str(B/'seleccion.ppm').replace('\\','/')+'\n').encode())
 mon.sendall(b'sendkey ctrl-shift-c 80\n');time.sleep(.5)
 pastecmd="export XDG_RUNTIME_DIR=/run/user/1000; export WAYLAND_DISPLAY=$(basename $(find /run/user/1000 -maxdepth 1 -type s -name 'wayland-*' | head -1)); wl-paste --no-newline"
 out=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/bash -c '+shlex.quote(pastecmd))
 assert 'ULTRA-COPIA-RUST-25' in out, out
 print('PORTAPAPELES-COPIAR-OK',flush=True)

 mon.sendall(('screendump '+str(B/'terminal.ppm').replace('\\','/')+'\n').encode())
 time.sleep(1)
 print('TERMINAL-QEMU-OK',flush=True)
 # Test actual keyboard shortcuts, not only their config text.
 out=command('ultra-entrar /usr/local/bin/ultra-terminal --ayuda-texto')
 assert 'Centro de ayuda' in out or 'CENTRO DE AYUDA' in out
 assert 'ultra latencia guardar' in out and 'Ctrl + Shift + Esc' in out
 def wait_title(title):
  for _ in range(25):
   rr=clients()
   if any(r.get('title')==title for r in rr):return True
   time.sleep(.4)
  return False
 def key(name):
  mon.sendall(('sendkey '+name+' 80\n').encode());time.sleep(.2)
 def snapshot(name):
  mon.sendall(('screendump '+str(B/name).replace('\\','/')+'\n').encode());time.sleep(.5)
 key('meta_l-f1')
 assert wait_title('ULTRA / Centro de ayuda')
 time.sleep(.5);snapshot('ayuda-inicio.ppm')
 key('1');key('ret');snapshot('ayuda-atajos.ppm')
 key('q');key('ret')
 for _ in range(20):
  if not any(r.get('title')=='ULTRA / Centro de ayuda' for r in clients()):break
  time.sleep(.4)
 else:raise RuntimeError('ayuda no cerro')
 print('AYUDA-RUST-REAL',flush=True)
 key('meta_l-i')
 assert wait_title('ULTRA Desktop'), 'Centro grafico de ajustes no abrio'
 time.sleep(1);snapshot('ajustes.ppm')
 center=next(r for r in clients() if r.get('title')=='ULTRA Desktop')
 centerpid=int(center['pid'])
 info=command(f'cat /proc/{centerpid}/status')
 rss=re.search(r'VmRSS:\s+(\d+)\s+kB',info)
 assert rss and re.search(r'Uid:\s+1000\s+1000\s+1000\s+1000',info)
 print('CENTRO-RSS-MIB',round(int(rss[1])/1024,2),flush=True)
 key('esc')
 for _ in range(15):
  if 'CENTRO-FINALIZADO' in command(f'test ! -d /proc/{centerpid} && echo CENTRO-FINALIZADO || true'):break
  time.sleep(.2)
 else:raise RuntimeError('El centro sigue residente al cerrarlo')
 print('CENTRO-FINALIZADO',flush=True)
 assert not any(r.get('title')=='ULTRA Desktop' for r in clients()),'Centro de ajustes no cerro'
 key('meta_l-spc')
 assert wait_title('ULTRA Desktop'), 'Aplicaciones no abrio'
 time.sleep(.8);snapshot('aplicaciones.ppm')
 key('esc')
 assert not any(r.get('title')=='ULTRA Desktop' for r in clients()),'Aplicaciones no cerro'
 key('meta_l-tab')
 assert wait_title('ULTRA Desktop'), 'Vista de escritorios no abrio'
 time.sleep(.8);snapshot('escritorios.ppm')
 key('esc')
 assert not any(r.get('title')=='ULTRA Desktop' for r in clients()),'Escritorios no cerro'
 key('ctrl-shift-esc')
 assert wait_title('ULTRA-Tareas')
 key('alt-f4')
 key('alt-f2')
 assert wait_title('ULTRA Desktop'), 'Busqueda no abrio'
 key('t');key('e');key('r');key('m')
 time.sleep(.7);snapshot('buscar.ppm')
 key('ret')
 assert not any(r.get('title')=='ULTRA Desktop' for r in clients()),'Busqueda no cerro'
 # Real desktop switching: compositor-reported workspace is authoritative.
 for num in (2,9,1):
  key('meta_l-'+str(num))
  for _ in range(15):
   out=command(hypr+'-j activeworkspace')
   try:
    data=json.loads(out[out.index('{'):out.rindex('}')+1])
    if data.get('id')==num:break
   except (ValueError,KeyError):pass
   time.sleep(.2)
  else:raise RuntimeError('Super+numero no cambio de escritorio: '+str(num))
 print('SUPER-NUMEROS-REALES',flush=True)
 out=command(hypr+'-j activewindow')
 active=json.loads(out[out.index('{'):out.rindex('}')+1])
 assert active.get('address') and active.get('workspace',{}).get('id')==1
 key('meta_l-shift-2')
 for _ in range(15):
  moved=next((r for r in clients() if r.get('address')==active['address']),{})
  if moved.get('workspace',{}).get('id')==2:break
  time.sleep(.2)
 else:raise RuntimeError('Mover ventana con Super+Shift+2 no funciono')
 print('SUPER-MOVER-VENTANA-REAL',flush=True)
 print('GRAFITO-CENTRO-GTK-REAL',flush=True)
 print('ATAJOS-COMUNES-REALES',flush=True)

 # Close the synthetic Hyprland session; exercise the older EFI's Cage entry
 # which still invokes the name foot. It must resolve to the Rust launcher.
 command(hypr+'dispatch '+shlex.quote('hl.dsp.exit()')+' || true')
 for _ in range(30):
  out=command('pidof Hyprland || true')
  if not re.search(r'\b[0-9]+\b',out.replace('ultra:~#','')):break
  time.sleep(.5)
 time.sleep(2)
 command("ultra-escritorio --software >/tmp/terminal-cage.log 2>&1 & true")
 for _ in range(40):
  out=command('pidof cage && pidof alacritty || true')
  if len(re.findall(r'\b[0-9]+\b',out.replace('ultra:~#','')))>=2:break
  time.sleep(.5)
 else:
  print(command("tail -60 /tmp/terminal-cage.log; tail -60 /arch/run/ultra-escritorio/ultima.log 2>/dev/null || true"),flush=True)
  raise RuntimeError('Cage no arranco con terminal Rust')
 command('test -z "$(pidof foot || true)"')
 mon.sendall(('screendump '+str(B/'cage.ppm').replace('\\','/')+'\n').encode())
 print('CAGE-RUST-RESCATE-OK',flush=True)
 time.sleep(2)
 for key in ('e','x','i','t','ret'):
  mon.sendall(('sendkey '+key+' 70\n').encode());time.sleep(.15)
 for attempt in range(40):
  out=command('pidof cage || true')
  if not re.search(r'\b[0-9]+\b',out.replace('ultra:~#','')):break
  if attempt==15:
   mon.sendall(b'sendkey ctrl-c 80\n');time.sleep(.2)
   for k in ('e','x','i','t','ret'):mon.sendall(('sendkey '+k+' 80\n').encode());time.sleep(.2)
  time.sleep(.5)
 else:raise RuntimeError('Cage no regreso a consola')
 print('RECUPERACION-CONSOLA-OK',flush=True)

 if opts.package:
  # All disposable desktop sessions have exited before EROFS work.
  time.sleep(2)
  prep="set -e; mkdir -p /tmp/etapa /tmp/nuevo /tmp/instalado; mkfs.ext4 -F -q /dev/vdb; mount /dev/vdb /tmp/etapa; mount -t erofs -o ro /dev/vda1 /tmp/instalado; test -s /tmp/instalado/ULTRA-SISTEMA; sha256sum /dev/vda1"
  out=command('ultra-entrar /usr/bin/bash -c '+shlex.quote(prep),60)
  expected=opts.expected_base_sha or ('1956a77cee2ff2674501a2c4e878f6a6bb09a83c4396c34167e726ddf6abeade' if opts.archivos else '7d026241bf64147c77861f993698b81c2dbf58f25af413421ad3cb4b485f5cbf')
  assert re.fullmatch(r'[0-9a-f]{64}',expected) and expected in out,out
  command("ultra-entrar /usr/bin/bash -c 'mkdir /tmp/etapa/raiz; cp -a /tmp/instalado/. /tmp/etapa/raiz/'",240)
  command("ultra-entrar /usr/bin/tar -xf /tmp/terminal.tar --exclude='tmp/*' -C /tmp/etapa/raiz")
  print(command('ultra-entrar /usr/bin/python /tmp/retirar-foot.py /tmp/etapa/raiz',60),flush=True)
  print(command('ultra-entrar /usr/bin/python /tmp/paquetes.py / erofs-utils',240),flush=True)
  if not opts.archivos:print(command('ultra-entrar /usr/bin/python /tmp/paquetes.py /tmp/etapa/raiz python-gobject',240),flush=True)
  command("ultra-entrar /usr/bin/chroot /tmp/etapa/raiz /usr/bin/python -c 'import gi; gi.require_version(\"Gtk\",\"3.0\"); from gi.repository import Gtk'")
  pack="""set -euxo pipefail
root=/tmp/etapa/raiz
image=/tmp/etapa/terminal.erofs
test -x "$root/usr/bin/alacritty"
test -x "$root/usr/local/bin/ultra-terminal"
test -x "$root/usr/local/bin/ultra-centro"
test -s "$root/etc/ultra/wallpaper-grafito.png"
test ! -e "$root/usr/bin/foot"
test "$(readlink "$root/usr/local/bin/foot")" = ultra-terminal
mkfs.erofs --quiet --workers=2 -zlz4hc,level=8 -T 0 "$image" "$root"
fsck.erofs "$image"
mount -t erofs -o ro,loop "$image" /tmp/nuevo
cmp "$root/ULTRA-SISTEMA" /tmp/nuevo/ULTRA-SISTEMA
cmp "$root/usr/bin/alacritty" /tmp/nuevo/usr/bin/alacritty
cmp "$root/usr/local/bin/ultra-terminal" /tmp/nuevo/usr/local/bin/ultra-terminal
cmp "$root/etc/ultra/alacritty.toml" /tmp/nuevo/etc/ultra/alacritty.toml
cmp "$root/etc/ultra/hyprland.lua" /tmp/nuevo/etc/ultra/hyprland.lua
cmp "$root/usr/local/libexec/ultra-preparar-limites" /tmp/nuevo/usr/local/libexec/ultra-preparar-limites
n=$(stat -c %s "$image")
test "$n" -lt 4294967296
sum=$(sha256sum "$image" | cut -d' ' -f1)
dd if="$image" of=/dev/vdc bs=4M conv=fsync status=none
printf 'IMAGEN-PC %s %s\\n' "$n" "$sum"
"""
  if opts.auxiliares:
   checks=[]
   for location,exe in [('libexec','ultra-medir-sesion-rust'),('bin','ultra-usb-watch'),('bin','ultra-portapapeles-vigilar'),('bin','ultra-espacio-vigilar')]:
    f=f'usr/local/{location}/{exe}'
    checks.append(f'test -x "$root/{f}" && cmp "$root/{f}" "/tmp/nuevo/{f}"')
   pack=pack.replace('n=$(stat -c %s "$image")', '\n'.join(checks)+'\nn=$(stat -c %s "$image")')
  ps=B/'empaquetar-terminal.sh';ps.write_text(pack,encoding='utf-8',newline='\n')
  put(ps,'/arch/tmp/empaquetar-terminal.sh')
  print('EMPAQUETANDO TERMINAL',flush=True)
  out=command('ultra-entrar /usr/bin/bash /tmp/empaquetar-terminal.sh',1200)
  print(out[-2000:],flush=True)
  m=re.search(r'IMAGEN-PC (\d+) ([a-f0-9]{64})',out);assert m,out
  n=int(m[1]);h=hashlib.sha256();dest=B/'sistema-pc.erofs'
  with output.open('rb') as src,dest.open('xb') as dst:
   remaining=n
   while remaining:
    part=src.read(min(remaining,4*1024**2));assert part
    h.update(part);dst.write(part);remaining-=len(part)
  assert h.hexdigest()==m[2]
  (B/'imagen.json').write_text(json.dumps(dict(bytes=n,sha256=m[2],base=expected),indent=2),encoding='utf-8')
  print('EXPORT VERIFIED',dest,m[2],flush=True)

finally:
 server.shutdown()
 if 'qmp' in locals():qfile.close();qmp.close()
 if 'mon' in locals():mon.close()
 if c:
  try:c.sendall(b'poweroff\n');q.wait(timeout=10)
  except (OSError,subprocess.TimeoutExpired):pass
  c.close()
 if q.poll() is None:q.terminate();q.wait(timeout=10)
 transcript.close();log.close()
