#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Boot the packaged EROFS and compare all unchanged entries against the old image."""
import hashlib,json,pathlib,re,shlex,socket,subprocess,tarfile,time,sys,io,struct,uuid,zlib
ROOT=pathlib.Path(__file__).resolve().parents[1];BUILD=(ROOT/"build").resolve()
out=(ROOT/sys.argv[1]).resolve()
assert out.is_relative_to(BUILD) and out.name.startswith("ultra-e-menu-")
meta=json.loads((out/"imagen.json").read_text())
def sha(p):
 with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
source=out/"sistema-pc.erofs";old=BUILD/"ultra-e-menu-20261226-142048/sistema-pc.erofs";kernel=BUILD/"grafito-menu-039/ULTRA-PC.EFI"
assert sha(source)==meta["sha256"] and sha(old)==meta["base"] and sha(kernel)==meta["efi"]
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

disk=gpt_from_erofs(source,out/"boot-candidate.img")
with tarfile.open(out/"boot-probe.tar","x") as tf:
 for name,p in [("tmp/compare-menu.py",ROOT/"scripts/probar_e_comparar.py"),("tmp/menu-payload-sha256.json",out/"payload-sha256.json")]:
  i=tf.gettarinfo(str(p),name);i.mode=0o644;i.uid=i.gid=0
  with p.open("rb") as f:tf.addfile(i,f)
with socket.socket() as sock:sock.bind(("127.0.0.1",0));port=sock.getsockname()[1]
qlog=(out/"qemu-boot.log").open("wb");slog=(out/"serial-boot.log").open("wb")
q=subprocess.Popen(["C:/Program Files/qemu/qemu-system-x86_64.exe","-machine","pc","-accel","whpx","-cpu","host","-smp","2","-m","3072","-kernel",str(kernel),"-drive",f"file={disk},format=raw,if=virtio,snapshot=on","-drive",f"file={old},format=raw,if=virtio,readonly=on","-drive",f"file={out/'boot-probe.tar'},format=raw,if=virtio,readonly=on","-vga","virtio","-display","none","-nic","none","-no-reboot","-serial",f"tcp:127.0.0.1:{port},server=on,wait=on"],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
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
 c.sendall(b"e\n")
 t=wait_for(b"Al cerrar Grafito o Hyprland",30).decode(errors="replace");print(t,flush=True);report.append(t)
 assert "CENTRO DE ESCRITORIO" in t and "Grafito Estable [0.50]" in t and "Grafito Experimental [0.56]" in t and "Hyprland NVIDIA (rescate y juegos)" in t and "Hyprland automatico (rescate)" in t
 c.sendall(b"6\r");wait_for(b"ultra:~#",20)
 cmd("ultra-entrar /usr/bin/tar -xf /dev/vdc -C /")
 t=arch("set -e; test $(cat /usr/local/libexec/grafito/version) = 0.50; test $(cat /usr/local/libexec/grafito-experimental/version) = 0.56; sha256sum /usr/local/libexec/grafito/grafito-kms-lab /usr/local/libexec/grafito-experimental/grafito-kms-lab; grep -m1 'GRAFITO KMS' /usr/local/libexec/grafito-experimental/seat-supervisor.sh; test -x /usr/local/libexec/ultra-grafito-sesion; test -x /usr/local/libexec/ultra-grafito-experimental; test -x /usr/local/libexec/grafito-experimental/ultra-sonido; sha256sum /usr/local/libexec/grafito-experimental/ultra-sonido")
 assert json.loads((out/"payload-sha256.json").read_text())["usr/local/libexec/grafito-experimental/grafito-kms-lab"] in t
 assert "GRAFITO KMS 0.56" in t and "78b6bc162ddb200bd05fcab07b7183653c596140c5adc79712475763e84b3811" in t and "4c6cd48fba15ec9703bb489337689e56aed782c35ea919467ad658d36dcd5a86" in t
 t=arch("set -e; cd /; python -c 'import json,hashlib,pathlib; m=json.load(open(\"/tmp/menu-payload-sha256.json\")); assert len(m)==27; assert all(hashlib.sha256(pathlib.Path(k).read_bytes()).hexdigest()==v for k,v in m.items())'; ldd /usr/local/libexec/grafito-experimental/grafito-kms-lab")
 assert "not found" not in t
 t=arch("set -e; exe=/usr/local/libexec/grafito-experimental/grafito-kms-lab; result=0; output=$($exe --invalid 2>&1) || result=$?; test $result = 1; printf '%s\\n' \"$output\"; case \"$output\" in *usage:*grafito-kms-lab*) :;; *) exit 1;; esac; if test -c /dev/dri/card0; then $exe --inspect /dev/dri/card0; else echo GRAFITO_ULTRA_QEMU_NO_DRM_CARD; fi")
 assert "usage: grafito-kms-lab" in t

 print("ULTRA_E_DUAL_BOOT_056_PASS",flush=True);report.append("ULTRA_E_DUAL_BOOT_056_PASS")
 t=arch("set -e; mkdir -p /tmp/oldsys /tmp/newsys; mount -t erofs -o ro /dev/vdb /tmp/oldsys; mount -t erofs -o ro /dev/vda1 /tmp/newsys; python /tmp/compare-menu.py",600)
 assert "ULTRA_E_FULL_COMPARE_PASS" in t
finally:
 (out/"report-boot.txt").write_text("\n".join(report),encoding="utf8")
 if c:
  try:c.sendall(b"poweroff\n");q.wait(timeout=12)
  except (OSError,subprocess.TimeoutExpired):pass
  c.close()
 if q.poll() is None:q.terminate();q.wait(timeout=10)
 qlog.close();slog.close()
