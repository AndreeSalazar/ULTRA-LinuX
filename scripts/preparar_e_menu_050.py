#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Package only the E menu and its Grafito bundle from an exact ULTRA copy in QEMU."""
import hashlib,json,pathlib,re,shlex,socket,subprocess,tarfile,time,sys,io
ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/"build").resolve()
BASE="10be7d771c1b7f940cbbf425889deb192b14534575837e97ca7ab7e413b964cd"
EFI="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
base=BUILD/"ultra-e-menu-20261226-075113/sistema-pc.erofs"
assert sha(base)==BASE
disk=BUILD/"ultra-e-menu-20261226-075113/boot-candidate.img"
kernel=BUILD/"grafito-menu-039/ULTRA-PC.EFI"
assert sha(kernel)==EFI and disk.is_file()
assert "ULTRA_E_BOOT_049_PASS" in (disk.parent/"report-boot.txt").read_text(encoding="utf8")
stage50=BUILD/"grafito-050"
manifest=json.loads((stage50/"profile-050-sha256.json").read_text())
for name,h in manifest.items():
    assert sha(stage50/name)==h,(name,h)
out=BUILD/("ultra-e-menu-"+time.strftime("%Y%m%d-%H%M%S"));out.mkdir()
payload=out/"menu-payload.tar"
files={
 "usr/local/libexec/ultra-menu":(ROOT/"src/rootfs/bin/ultra-menu",0o755),
 "usr/local/libexec/ultra-grafito-sesion":(ROOT/"src/rootfs/bin/ultra-grafito-sesion",0o755),
 "usr/local/bin/steam":(ROOT/"src/rootfs/bin/steam",0o755),
 "usr/local/bin/ultra-archivos":(ROOT/"src/rootfs/bin/ultra-archivos",0o755),
 "usr/local/bin/ultra-archivos-motor":(BUILD/"archivos-051/ultra-archivos-motor",0o755),
 "usr/local/libexec/grafito/grafito-kms-lab":(stage50/"grafito-kms-050",0o755),
 "usr/local/libexec/grafito/seat-supervisor.sh":(stage50/"seat-supervisor-050.sh",0o755),
 "usr/local/libexec/grafito/native-editor.py":(stage50/"native-editor-050.py",0o755),
 "usr/local/libexec/grafito/lumen.rgba":(stage50/"lumen-050.rgba",0o644),
 "usr/local/libexec/grafito/marea.rgba":(stage50/"marea-050.rgba",0o644),
 "usr/local/libexec/grafito/fonts/NotoColorEmoji.ttf":(stage50/"NotoColorEmoji-050.ttf",0o644),
 "usr/local/libexec/grafito/fonts/NotoColorEmoji-LICENSE.txt":(stage50/"NotoColorEmoji-050-LICENSE.txt",0o644),
}
contents={
 "usr/local/libexec/grafito/version":b"0.50\n",
 "usr/local/libexec/grafito/grafito-fonts.conf":(stage50/"grafito-fonts-050.conf.in").read_bytes().replace(b"@GRAFITO_ASSET_DIR@",b"/usr/local/libexec/grafito/fonts")
}
def write_bytes(tf,name,b,mode=0o644):
    i=tarfile.TarInfo(name);i.size=len(b);i.mode=mode;i.uid=i.gid=0;i.mtime=0;tf.addfile(i,io.BytesIO(b))
with tarfile.open(payload,"x") as tf:
    for name,(src,mode) in files.items():
        i=tf.gettarinfo(str(src),name);assert i.isreg();i.uid=i.gid=0;i.mode=mode;i.mtime=0
        with src.open("rb") as f:tf.addfile(i,f)
    for name,b in contents.items():write_bytes(tf,name,b)
checks={n:sha(p) for n,(p,_) in files.items()};checks.update({n:hashlib.sha256(b).hexdigest() for n,b in contents.items()})
(out/"payload-sha256.json").write_text(json.dumps(checks,indent=2)+"\n")
with tarfile.open(out/"probe.tar","x") as tf:
    for name,src in [("tmp/menu-payload.tar",payload),("tmp/probar_menu.py",ROOT/"scripts/probar_menu.py"),("tmp/paquetes.py",BUILD/"gestion-pc/paquetes.py"),("tmp/archivos-pruebas",BUILD/"archivos-051/pruebas-linux"),("tmp/probar_steam_grafito.py",ROOT/"scripts/probar_steam_grafito.py"),("tmp/steam-wrapper",ROOT/"src/rootfs/bin/steam")]:
        i=tf.gettarinfo(str(src),name);i.mode=0o755 if name=="tmp/archivos-pruebas" else 0o644;i.uid=i.gid=0
        with src.open("rb") as f:tf.addfile(i,f)
    write_bytes(tf,"tmp/menu-sha256.txt","".join(f"{h}  {n}\n" for n,h in checks.items()).encode())
    write_bytes(tf,"tmp/menu-exclude.txt","".join(f"/{n}\n" for n in checks).encode())
qemu=pathlib.Path("C:/Program Files/qemu/qemu-system-x86_64.exe")
stage=out/"etapa.qcow2";output=out/"salida.raw"
subprocess.run([str(qemu.parent/"qemu-img.exe"),"create","-f","qcow2",str(stage),"24G"],check=True,creationflags=subprocess.CREATE_NO_WINDOW)
with output.open("xb") as f:f.truncate(4*1024**3)
with socket.socket() as sock:sock.bind(("127.0.0.1",0));port=sock.getsockname()[1]
qlog=(out/"qemu.log").open("wb");slog=(out/"serial.log").open("wb")
q=subprocess.Popen([str(qemu),"-machine","pc","-accel","whpx","-cpu","host","-smp","4","-m","4096","-kernel",str(kernel),"-drive",f"file={disk},format=raw,if=virtio,snapshot=on","-drive",f"file={out/'probe.tar'},format=raw,if=virtio,readonly=on","-drive",f"file={stage},format=qcow2,if=virtio","-drive",f"file={output},format=raw,if=virtio","-vga","virtio","-display","none","-nic","user,model=virtio-net-pci","-no-reboot","-serial",f"tcp:127.0.0.1:{port},server=on,wait=on"],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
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
def cmd(command,seconds=90):
    global seq
    seq+=1;mark=f"ULTRA_E_{seq}:"
    c.sendall((command+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
    t=wait_for((mark+r"\d+\r?\n").encode(),seconds).decode(errors="replace").replace("\r","")
    report.append(t);print(t[-5000:],flush=True)
    if not re.search(mark+r"0\n",t):raise RuntimeError("guest command failed")
    return t
def arch(command,seconds=90):return cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(command),seconds)
try:
    c=connect();c.settimeout(.3);wait_for(b"ultra:~#",120)
    cmd("stty -echo")
    cmd("ultra-entrar /usr/bin/tar -xf /dev/vdb -C /")
    t=arch("set -e; mkdir -p /tmp/etapa /tmp/instalado /tmp/nuevo; test $(blockdev --getsize64 /dev/vdc) -eq 25769803776; test $(blockdev --getsize64 /dev/vdd) -eq 4294967296; mkfs.ext4 -F -q /dev/vdc; mount /dev/vdc /tmp/etapa; mount -t erofs -o ro /dev/vda1 /tmp/instalado; test -s /tmp/instalado/ULTRA-SISTEMA; sha256sum /dev/vda1; grep -m1 'GRAFITO KMS' /tmp/instalado/usr/local/libexec/grafito/seat-supervisor.sh",90)
    assert BASE in t
    arch("set -e; /tmp/archivos-pruebas --test-threads=1; /usr/bin/python /tmp/probar_steam_grafito.py /tmp/steam-wrapper",120)
    arch("set -e; mkdir /tmp/etapa/raiz; cp -a /tmp/instalado/. /tmp/etapa/raiz/; tar -xf /tmp/menu-payload.tar -C /tmp/etapa/raiz; cd /tmp/etapa/raiz; sha256sum -c /tmp/menu-sha256.txt; bash -n usr/local/libexec/ultra-menu; bash -n usr/local/libexec/ultra-grafito-sesion; bash -n usr/local/libexec/grafito/seat-supervisor.sh; bash -n usr/local/bin/steam; PYTHONPYCACHEPREFIX=/tmp/grafito-pycache python -m py_compile usr/local/bin/ultra-archivos usr/local/libexec/grafito/native-editor.py; python /tmp/probar_menu.py /tmp/etapa/raiz/usr/local/libexec/ultra-menu",300)
    arch('if ! command -v mkfs.erofs >/dev/null; then for p in /sys/class/net/*; do iface=${p##*/}; [ "$iface" = lo ] && continue; ip link set "$iface" up; ip addr replace 10.0.2.15/24 dev "$iface"; ip route replace default via 10.0.2.2; break; done; echo nameserver 10.0.2.3 > /etc/resolv.conf; python /tmp/paquetes.py / erofs-utils; fi; command -v mkfs.erofs; command -v fsck.erofs',240)
    print("EMPAQUETANDO EROFS DE E (solo copia aislada)",flush=True)
    command=r'''set -e
root=/tmp/etapa/raiz
image=/tmp/etapa/menu.erofs
mkfs.erofs --quiet --workers=4 -zlz4hc,level=8 -T 0 "$image" "$root"
fsck.erofs "$image"
mount -t erofs -o ro,loop "$image" /tmp/nuevo
cd /tmp/nuevo
sha256sum -c /tmp/menu-sha256.txt
for f in ULTRA-SISTEMA usr/local/libexec/ultra-sesion usr/local/libexec/ultra-hyprland usr/bin/Hyprland etc/ultra/hyprland.lua; do cmp "/tmp/instalado/$f" "/tmp/nuevo/$f"; done
if command -v rsync >/dev/null; then
  rsync -rlHnci --delete --exclude-from=/tmp/menu-exclude.txt /tmp/instalado/ /tmp/nuevo/ > /tmp/menu-diff
  # Directory entries may differ only because the bundle added fonts.
  grep -vE '^(\.*d|cd)[^ ]* usr/local/libexec/grafito/fonts/?$' /tmp/menu-diff > /tmp/menu-diff-files || true
  test ! -s /tmp/menu-diff-files || { cat /tmp/menu-diff-files; exit 3; }
  echo ULTRA_E_UNCHANGED_FILES_PASS
fi
python /tmp/probar_menu.py /tmp/nuevo/usr/local/libexec/ultra-menu
n=$(stat -c %s "$image"); test "$n" -lt 4294967296
sum=$(sha256sum "$image" | cut -d " " -f1)
dd if="$image" of=/dev/vdd bs=4M conv=fsync status=none
printf "IMAGEN-PC %s %s\n" "$n" "$sum"
'''
    t=arch(command,1200)
    m=re.search(r"IMAGEN-PC (\d+) ([a-f0-9]{64})",t);assert m
    n=int(m[1]);h=hashlib.sha256();dest=out/"sistema-pc.erofs"
    with output.open("rb") as src,dest.open("xb") as dst:
        remaining=n
        while remaining:
            b=src.read(min(remaining,4*1024**2));assert b;h.update(b);dst.write(b);remaining-=len(b)
    assert h.hexdigest()==m[2]
    (out/"imagen.json").write_text(json.dumps({"bytes":n,"sha256":m[2],"base":BASE,"efi":EFI,"payload_sha256":sha(payload)},indent=2))
    print("ULTRA_E_EXPORT_VERIFIED",dest,m[2],flush=True)
finally:
    (out/"report.txt").write_text("\n".join(report),encoding="utf8")
    if c:
        try:c.sendall(b"poweroff\n");q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();slog.close()
