#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Test terminal input, selector and native dominance in isolated QEMU."""
import hashlib,json,pathlib,re,shlex,socket,subprocess,tarfile,time
ROOT=pathlib.Path(__file__).resolve().parents[1];BUILD=(ROOT/"build").resolve()
out=BUILD/("terminal-dominio-qemu-"+time.strftime("%Y%m%d-%H%M%S"));out.mkdir()
disk=BUILD/"ultra-e-menu-057-20261227-110459/boot-candidate.img"
kernel=BUILD/"grafito-menu-039/ULTRA-PC.EFI"
assert disk.is_file() and kernel.is_file()
with kernel.open("rb") as f:assert hashlib.file_digest(f,"sha256").hexdigest()=="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
sources={
 "usr/local/bin/ultra-terminal":"build/terminal-interactivo/ultra-terminal",
 "usr/local/bin/ultra-personalizar":"src/rootfs/bin/ultra-personalizar",
 "usr/local/bin/ultra-tema":"src/rootfs/bin/ultra-tema",
 "usr/local/bin/ultra-centro":"src/rootfs/bin/ultra-centro",
 "usr/local/bin/ultra-super":"src/rootfs/bin/ultra-super",
 "etc/ultra/hyprland.lua":"src/rootfs/desktop/hyprland.lua",
 "etc/ultra/waybar.css":"src/rootfs/desktop/waybar.css",
 "etc/ultra/waybar.jsonc":"src/rootfs/desktop/waybar.jsonc",
 "etc/ultra/mako.conf":"src/rootfs/desktop/mako.conf",
 "etc/ultra/fuzzel.ini":"src/rootfs/desktop/fuzzel.ini",
 "etc/ultra/centro.css":"src/rootfs/desktop/centro.css",
}
with tarfile.open(out/"visual-probe-v2.tar","x") as tf:
 for rel in set(sources.values())|{"scripts/probar_terminal_interactivo.py","scripts/probar_esmeralda.py","build/terminal-interactivo/pruebas-linux","src/rootfs/desktop/eww.yuck","src/rootfs/desktop/eww.scss","src/rootfs/desktop/alacritty.toml"}:
  path=ROOT/rel;i=tf.gettarinfo(str(path),"tmp/esmeralda/"+rel);i.uid=i.gid=0;i.mode=0o755 if "/bin/" in rel or rel.startswith("build/terminal-interactivo/") else 0o644
  with path.open("rb") as f:tf.addfile(i,f)
print(out,flush=True)
with socket.socket() as sock:sock.bind(("127.0.0.1",0));port=sock.getsockname()[1]
with socket.socket() as sock:sock.bind(('127.0.0.1',0));monport=sock.getsockname()[1]
qlog=(out/"qemu-visual-v2.log").open("wb");slog=(out/"serial-visual-v2.log").open("wb")
q=subprocess.Popen(["C:/Program Files/qemu/qemu-system-x86_64.exe","-machine","pc","-accel","whpx","-cpu","host","-smp","2","-m","3072","-kernel",str(kernel),"-drive",f"file={disk},format=raw,if=virtio,snapshot=on","-drive",f"file={out/'visual-probe-v2.tar'},format=raw,if=virtio,readonly=on","-vga","virtio","-display","none","-nic","none","-no-reboot","-monitor",f"tcp:127.0.0.1:{monport},server=on,wait=off","-serial",f"tcp:127.0.0.1:{port},server=on,wait=on"],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
c=None;pending=b"";seq=0;report=[]
def connect():
 for _ in range(100):
  try:return socket.create_connection(("127.0.0.1",port),timeout=1)
  except OSError:
   if q.poll() is not None:raise RuntimeError("VM exited")
   time.sleep(.2)
 raise RuntimeError("connect timed out")
def wait_for(pat,seconds=90):
 global pending
 end=time.monotonic()+seconds
 while time.monotonic()<end:
  m=re.search(pat,pending)
  if m:
   b=pending[:m.end()];pending=pending[m.end():];return b
  if q.poll() is not None:raise RuntimeError("VM exited")
  try:
   b=c.recv(65536)
   if not b:raise RuntimeError("serial EOF")
   slog.write(b);slog.flush();pending+=b
  except socket.timeout:pass
 raise RuntimeError(f"timeout: {pending[-2000:]!r}")
def cmd(s,seconds=90):
 global seq
 seq+=1;mark=f"E_BOOT_{seq}:"
 c.sendall((s+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
 t=wait_for((mark+r"\d+\r?\n").encode(),seconds).decode(errors="replace").replace("\r","")
 report.append(t);print(t[-5000:],flush=True)
 if not re.search(mark+r"0\n",t):raise RuntimeError("guest command failed")
 return t
def arch(s,seconds=90):return cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(s),seconds)
try:
 c=connect();c.settimeout(.3);wait_for(b"ultra:~#",120);cmd("stty -echo")
 cmd("ultra-entrar /usr/bin/tar -xf /dev/vdb -C /")
 arch("set -e; /tmp/esmeralda/build/terminal-interactivo/pruebas-linux; python -B /tmp/esmeralda/scripts/probar_terminal_interactivo.py /tmp/esmeralda/build/terminal-interactivo/ultra-terminal",90)
 for target,rel in sources.items():
  cmd("mount --bind /arch/tmp/esmeralda/"+rel+" /arch/"+target)
 # Run only the disposable VM's software desktop. No access to physical GPU or files.
 mon=socket.create_connection(("127.0.0.1",monport),timeout=5)
 mon.settimeout(1)
 cmd("ultra-escritorio --hyprland --software >/tmp/tubo-escritorio.log 2>&1 & true")
 def key(value,delay=1):
  mon.sendall(("sendkey "+value+" 80\n").encode());time.sleep(delay)
 def shot(name):
  f=out/name
  mon.sendall(("screendump "+f.as_posix()+"\n").encode())
  for _ in range(50):
   if f.is_file() and f.stat().st_size>10000:return
   time.sleep(.2)
  raise RuntimeError("Screenshot missing "+name)
 hypr="ultra-entrar /usr/bin/env XDG_RUNTIME_DIR=/run/user/1000 /usr/bin/hyprctl -i 0 "
 def clients():
  s=cmd(hypr+"-j clients 2>/dev/null || true")
  start=s.find("[");end=s.rfind("]")
  try:return json.loads(s[start:end+1]) if start>=0 and end>=start else []
  except ValueError:return []
 for _ in range(50):
  t=cmd("pidof waybar || true")
  if re.search(r"(?m)^\s*\d+(?: \d+)*\s*$",t.replace("ultra:~#", "")):break
  time.sleep(.5)
 else:raise RuntimeError("Waybar missing")
 time.sleep(2)
 def dispatch(command):
  import json
  code="hl.dsp.exec_cmd("+json.dumps(command)+")"
  cmd(hypr+"dispatch "+shlex.quote(code))
 def wait_client(predicate):
  for _ in range(25):
   rows=clients()
   found=next((r for r in rows if predicate(r)),None)
   if found:return found
   time.sleep(.3)
  raise RuntimeError("No matching client: "+str(rows))
 def type_keys(text):
  keys={" ":"spc","/":"slash","-":"minus","_":"shift-minus"}
  for ch in text:key(keys.get(ch,ch),.22)
  time.sleep(1.0)
 dispatch("ultra-terminal --hold --title=ULTRA-PRUEBA-TERMINAL /usr/bin/false")
 term=wait_client(lambda r:r.get("class")=="Alacritty")
 time.sleep(2)
 type_keys("touch /tmp/ultraheld")
 shot("entrada-antes-enter.ppm")
 cmd("ultra-entrar /usr/bin/test ! -e /tmp/ultraheld")
 key("ret",2)
 shot("entrada-despues-enter.ppm")
 cmd("ultra-entrar /usr/bin/test -f /tmp/ultraheld")
 print("ULTRA_HOLD_INTERACTIVE_REAL_PASS",flush=True)
 key("meta_l-r",1.2)
 wait_client(lambda r:r.get("title")=="ULTRA Desktop")
 type_keys("salud del sistema")
 time.sleep(.7)
 key("ret",2)
 for _ in range(20):
  rows=clients()
  if len([r for r in rows if r.get("class")=="Alacritty"])==2 and not any(r.get("title")=="ULTRA Desktop" for r in rows):break
  time.sleep(.3)
 else:raise RuntimeError("Selector did not launch exactly one terminal")
 print("ULTRA_SEARCH_UNIQUE_ACTION_PASS",flush=True)
 dispatch("alacritty --class steam_app_999999 --title ULTRA-TEST-GAME -e /usr/bin/sleep 60")
 game=wait_client(lambda r:r.get("class")=="steam_app_999999")
 assert game["fullscreen"]==2,game
 shot("dominio-juego.ppm")
 key("meta_l-alt-f11",1)
 game=wait_client(lambda r:r.get("class")=="steam_app_999999")
 assert game["fullscreen"]==0,game
 dispatch("alacritty --class blender --title ULTRA-TEST-WORK -e /usr/bin/sleep 60")
 work=wait_client(lambda r:r.get("class")=="blender")
 assert work["fullscreen"]==1,work
 shot("dominio-taller.ppm")
 key("meta_l-f12",1)
 work=wait_client(lambda r:r.get("class")=="blender")
 assert work["fullscreen"]==0,work
 print("ULTRA_DOMINIO_NATIVE_PASS simulated_classes=true",flush=True)
 key("meta_l-shift-m",1)
 mon.close()
finally:
 (out/"report-visual-v2.txt").write_text("\n".join(report),encoding="utf8")
 if c:
  try:c.sendall(b"poweroff\n");q.wait(timeout=12)
  except (OSError,subprocess.TimeoutExpired):pass
  c.close()
 if q.poll() is None:q.terminate();q.wait(timeout=10)
 qlog.close();slog.close()
