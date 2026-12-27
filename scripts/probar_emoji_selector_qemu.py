#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Test the real Hyprland emoji shortcut and Wayland clipboard in isolated QEMU."""
import hashlib,json,pathlib,re,shlex,socket,subprocess,tarfile,time
ROOT=pathlib.Path(__file__).resolve().parents[1];BUILD=(ROOT/"build").resolve()
out=BUILD/("emoji-selector-qemu-"+time.strftime("%Y%m%d-%H%M%S"));out.mkdir()
disk=BUILD/"ultra-e-menu-057-20261227-110459/boot-candidate.img"
kernel=BUILD/"grafito-menu-039/ULTRA-PC.EFI"
assert disk.is_file() and kernel.is_file()
with kernel.open("rb") as f:assert hashlib.file_digest(f,"sha256").hexdigest()=="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
sources={"etc/ultra/hyprland.lua":"src/rootfs/desktop/hyprland.lua"}
repo=BUILD/'ultra-pkg-fonts-20261227'
index=json.loads((repo/'index.json').read_text())
font_packages=[x for x in index['packages'] if x['architecture']=='any']
assert len(font_packages)==5
with tarfile.open(out/"visual-probe-v2.tar","x") as tf:
 files=[(ROOT/rel,rel) for rel in sources.values()]
 files += [(BUILD/'ultra-emoji-selector-20261227/ultra-emoji','ultra-emoji'),(BUILD/'ultra-pkg-051/x86_64-unknown-linux-musl/release/ultra-pkg','ultra-pkg'),
 (BUILD/'ultra-pkg-upstream-20261226-043047/lab-public.pem','public.pem'),(ROOT/'scripts/verificar_indice_ultra.py','verificar_indice_ultra.py')]
 files += [(x,'repo/'+x.name) for x in [repo/'index.json',repo/'index.sig',*sorted(repo.glob('*.upkg'))]]
 for path,rel in files:
  i=tf.gettarinfo(str(path),"tmp/esmeralda/"+rel);i.uid=i.gid=0;i.mode=0o755 if rel in ('ultra-emoji','ultra-pkg') else 0o644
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
 base='/tmp/esmeralda'
 args=' '.join('repo/'+x['artifact']+' '+x['sha256'] for x in font_packages)
 arch(f"set -e; cd {base}; python -B verificar_indice_ultra.py repo/index.json repo/index.sig public.pem d4690944a6cfd34c0f19bdb56c59fa4aec655cbf248036fe931c219c0d59a140 7; ./ultra-pkg componer /tmp/ultra-emoji-fonts {args}; ./ultra-emoji --check; mkdir -p /tmp/ultra-bin; cp -a /usr/local/bin/. /tmp/ultra-bin/; install -m 0755 ./ultra-emoji /tmp/ultra-bin/ultra-emoji")
 cmd("mount --bind /arch/tmp/ultra-bin /arch/usr/local/bin")
 for target,rel in sources.items():
  cmd("mount --bind /arch/tmp/esmeralda/"+rel+" /arch/"+target)
 # Fonts are visible only in this disposable guest and existing fonts remain.
 arch('set -e; home=$(getent passwd ultra | cut -d: -f6); install -d -o ultra -g ultra "$home/.local/share/fonts/ultra"; cp -a /tmp/ultra-emoji-fonts/usr/share/fonts/ultra/. "$home/.local/share/fonts/ultra/"; chown -R ultra:ultra "$home/.local/share/fonts/ultra"; setpriv --reuid=1000 --regid=1000 --clear-groups env HOME="$home" fc-cache -f')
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
 def clipboard():
  return arch("set -e; w=$(basename $(find /run/user/1000 -maxdepth 1 -type s -name 'wayland-*' | head -1)); setpriv --reuid=1000 --regid=1000 --clear-groups env XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=$w wl-paste --no-newline | od -An -tx1")
 key("meta_l-dot",2)
 # Fuzzel is a layer-shell surface, not a normal toplevel.
 cmd("pidof fuzzel")
 type_keys("peru")
 shot("emoji-peru.ppm")
 key("ret",2)
 clip=clipboard()
 assert "f0 9f 87 b5 f0 9f 87 aa" in clip,clip
 print("ULTRA_EMOJI_REAL_CLIPBOARD_PERU_PASS",flush=True)
 key("meta_l-dot",1.2)
 cmd("pidof fuzzel")
 type_keys("sonrisa")
 shot("emoji-sonrisa.ppm")
 key("esc",1)
 assert "f0 9f 87 b5 f0 9f 87 aa" in clipboard()
 print("ULTRA_EMOJI_CANCEL_PRESERVES_CLIPBOARD_PASS",flush=True)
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
