#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Test Esmeralda in a disposable ULTRA Hyprland VM without physical drives."""
import hashlib,json,pathlib,re,shlex,socket,subprocess,tarfile,time
ROOT=pathlib.Path(__file__).resolve().parents[1];BUILD=(ROOT/"build").resolve()
out=BUILD/("esmeralda-qemu-"+time.strftime("%Y%m%d-%H%M%S"));out.mkdir()
disk=BUILD/"ultra-e-menu-057-20261227-110459/boot-candidate.img"
kernel=BUILD/"grafito-menu-039/ULTRA-PC.EFI"
assert disk.is_file() and kernel.is_file()
with kernel.open("rb") as f:assert hashlib.file_digest(f,"sha256").hexdigest()=="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
sources={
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
 for rel in set(sources.values())|{"scripts/probar_esmeralda.py","src/rootfs/desktop/eww.yuck","src/rootfs/desktop/eww.scss","src/rootfs/desktop/alacritty.toml"}:
  path=ROOT/rel;i=tf.gettarinfo(str(path),"tmp/esmeralda/"+rel);i.uid=i.gid=0;i.mode=0o755 if "/bin/" in rel else 0o644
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
 arch("set -e; for d in /tmp/esmeralda/src/rootfs/desktop; do test -d $d; done; /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/env HOME=/tmp /usr/bin/python -B /tmp/esmeralda/scripts/probar_esmeralda.py",120)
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
 shot("esmeralda-escritorio.ppm")
 key("ctrl-alt-t",2)
 for _ in range(20):
  rows=clients()
  if rows:break
  time.sleep(.5)
 else:raise RuntimeError("No terminal window")
 key("meta_l-ctrl-y",.4)
 key("meta_l-n",2)
 for _ in range(20):
  rows=clients()
  if len(rows)>=2:break
  time.sleep(.5)
 else:raise RuntimeError("Second window not available")
 shot("esmeralda-ventanas.ppm")
 key("meta_l-f12",1)
 shot("esmeralda-maximizada.ppm")
 key("meta_l-f12",1)
 key("meta_l-i",2)
 for _ in range(12):
  rows=clients()
  if any("ULTRA Desktop"==r.get("title") for r in rows):break
  time.sleep(.5)
 else:
  print("CENTRO shortcut not mapped; using native dispatch",flush=True)
  cmd(hypr+"""dispatch 'hl.dsp.exec_cmd("ultra-centro ajustes")' 2>/dev/null || true""")
  time.sleep(3)
  rows=clients()
  assert any("ULTRA Desktop"==r.get("title") for r in rows),rows
 shot("esmeralda-centro.ppm")
 print("HYPRLAND_ESMERALDA_VM_SCREENSHOTS_PASS",flush=True);report.append("HYPRLAND_ESMERALDA_VM_SCREENSHOTS_PASS")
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
