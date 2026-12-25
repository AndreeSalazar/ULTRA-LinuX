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
B=build/('terminal-qemu-'+time.strftime('%Y%m%d-%H%M%S'))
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
bundle=B/'terminal.tar'
with tarfile.open(bundle,'w') as tar:
 for dst,src in files.items():
  info=tar.gettarinfo(str(src),dst)
  assert info.isreg()
  info.uid=0;info.gid=0;info.uname='root';info.gname='root'
  info.mode=0o755 if dst.startswith('usr/local/') or dst=='tmp/terminal-tests-linux' else 0o644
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
 print(command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/python /tmp/probar_terminal_acento.py',30),flush=True)
 out=command("ultra-entrar /usr/bin/bash -c '/tmp/terminal-tests-linux; /usr/bin/alacritty --version; /usr/local/bin/ultra-terminal --help; ldd /usr/bin/alacritty' ",60)
 print(out[-4000:],flush=True)
 assert '10 passed' in out and 'not found' not in out and 'alacritty ' in out.lower()
 print(command("ultra-entrar /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar_super.py",60),flush=True)
 print(command("ultra-entrar /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar_centro.py",60),flush=True)
 print(command("ultra-entrar /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar-menu-categorias.py /tmp/terminal-pruebas/src/rootfs/bin/ultra-ambiente",60),flush=True)
 print(command("ultra-entrar /usr/bin/env PYTHONPATH=/tmp/terminal-pruebas/src/rootfs/bin /usr/bin/python -B /tmp/terminal-pruebas/scripts/probar_tarjetas.py",80),flush=True)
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
 for key in ('e','x','i','t','ret'):
  mon.sendall(('sendkey '+key+' 70\n').encode());time.sleep(.15)
 for _ in range(20):
  out=command('pidof cage || true')
  if not re.search(r'\b[0-9]+\b',out.replace('ultra:~#','')):break
  time.sleep(.5)
 else:raise RuntimeError('Cage no regreso a consola')
 print('RECUPERACION-CONSOLA-OK',flush=True)

 if opts.package:
  # All disposable desktop sessions have exited before EROFS work.
  time.sleep(2)
  prep="set -e; mkdir -p /tmp/etapa /tmp/nuevo /tmp/instalado; mkfs.ext4 -F -q /dev/vdb; mount /dev/vdb /tmp/etapa; mount -t erofs -o ro /dev/vda1 /tmp/instalado; test -s /tmp/instalado/ULTRA-SISTEMA; sha256sum /dev/vda1"
  out=command('ultra-entrar /usr/bin/bash -c '+shlex.quote(prep),60)
  assert '7d026241bf64147c77861f993698b81c2dbf58f25af413421ad3cb4b485f5cbf' in out,out
  command("ultra-entrar /usr/bin/bash -c 'mkdir /tmp/etapa/raiz; cp -a /tmp/instalado/. /tmp/etapa/raiz/'",240)
  command("ultra-entrar /usr/bin/tar -xf /tmp/terminal.tar --exclude='tmp/*' -C /tmp/etapa/raiz")
  print(command('ultra-entrar /usr/bin/python /tmp/retirar-foot.py /tmp/etapa/raiz',60),flush=True)
  print(command('ultra-entrar /usr/bin/python /tmp/paquetes.py / erofs-utils',240),flush=True)
  print(command('ultra-entrar /usr/bin/python /tmp/paquetes.py /tmp/etapa/raiz python-gobject',240),flush=True)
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
  (B/'imagen.json').write_text(json.dumps(dict(bytes=n,sha256=m[2],base='7d026241bf64147c77861f993698b81c2dbf58f25af413421ad3cb4b485f5cbf'),indent=2),encoding='utf-8')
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
