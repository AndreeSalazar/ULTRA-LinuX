#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Resume only the verified disposable stage after a desktop transport interruption."""
import hashlib,json,pathlib,re,shlex,socket,subprocess,time,sys
ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/'build').resolve()
out=(ROOT/sys.argv[1]).resolve()
assert out.is_relative_to(BUILD) and out.name.startswith('grafito-kms-qemu-')
old=(out/'serial.log').read_text(errors='replace')
assert 'GRAFITO_CURSOR_CACHE_PASS uploaded_bytes=168' in old and 'GRAFITO_WAYLAND_VULKAN_PASS' in old and 'VERDE: PTY real' in old and 'KMS_CMD_9:0' in old
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'; disk=out/'prueba-gpt.img'; stage=out/'etapa.qcow2'; output=out/'salida.raw'; bundle=out/'probe.tar'
assert all(p.is_file() for p in [kernel,disk,stage,output,bundle])
assert hashlib.sha256(kernel.read_bytes()).hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
assert not (out/'sistema-pc.erofs').exists()
Q=pathlib.Path('C:/Program Files/qemu/qemu-system-x86_64.exe')
check=subprocess.run([str(Q.parent/'qemu-img.exe'),'check',str(stage)],capture_output=True,text=True,creationflags=subprocess.CREATE_NO_WINDOW)
print(check.stdout,check.stderr,flush=True)
assert check.returncode in (0,3),check.returncode
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu-resume.log').open('wb');slog=(out/'serial-resume.log').open('wb')
q=subprocess.Popen([str(Q),'-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','3072','-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on','-drive',f'file={bundle},format=raw,if=virtio,readonly=on','-drive',f'file={stage},format=qcow2,if=virtio','-drive',f'file={output},format=raw,if=virtio','-vga','virtio','-display','none','-nic','user,model=virtio-net-pci','-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
c=None;pending=b'';seq=0;report=[]
def connect():
    for _ in range(100):
        try:return socket.create_connection(('127.0.0.1',port),timeout=1)
        except OSError:
            if q.poll() is not None:raise RuntimeError('VM exited')
            time.sleep(.2)
    raise RuntimeError('connect timed out')
def wait_for(pat,seconds=90):
    global pending
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        m=re.search(pat,pending)
        if m:
            b=pending[:m.end()];pending=pending[m.end():];return b
        if q.poll() is not None:raise RuntimeError('VM exited')
        try:
            b=c.recv(65536)
            if not b:raise RuntimeError('serial EOF')
            slog.write(b);slog.flush();pending+=b
        except socket.timeout:pass
    raise RuntimeError(f'timeout: {pending[-2000:]!r}')
def cmd(s,seconds=90):
    global seq
    seq+=1;mark=f'RESUME_{seq}:'
    c.sendall((s+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
    b=wait_for((mark+r'\d+\r?\n').encode(),seconds)
    t=b.decode(errors='replace').replace('\r','');report.append(t);print(t[-5000:],flush=True)
    if not re.search(mark+r'0\n',t):raise RuntimeError('guest command failed')
    return t
def arch(s,seconds=90):return cmd('ultra-entrar /usr/bin/bash -c '+shlex.quote(s),seconds)
try:
    c=connect();c.settimeout(.3);wait_for(b'ultra:~#',120)
    cmd('stty -echo')
    cmd('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    arch('set -e; mkdir -p /tmp/etapa /tmp/instalado /tmp/nuevo; rc=0; e2fsck -p /dev/vdc || rc=$?; test "$rc" -le 1; mount /dev/vdc /tmp/etapa; mount -t erofs -o ro /dev/vda1 /tmp/instalado; test -s /tmp/instalado/ULTRA-SISTEMA; test -s /tmp/etapa/raiz/ULTRA-SISTEMA; cmp /tmp/instalado/ULTRA-SISTEMA /tmp/etapa/raiz/ULTRA-SISTEMA; if command -v rsync >/dev/null; then rsync -aHAX --numeric-ids --checksum /tmp/instalado/ /tmp/etapa/raiz/; else cp -a /tmp/instalado/. /tmp/etapa/raiz/; fi; tar -xf /tmp/menu-payload.tar -C /tmp/etapa/raiz; sync; python /tmp/probar_menu.py /tmp/etapa/raiz/usr/local/libexec/ultra-menu',300)
    arch('if ! command -v mkfs.erofs >/dev/null; then for p in /sys/class/net/*; do iface=${p##*/}; [ "$iface" = lo ] && continue; ip link set "$iface" up; ip addr replace 10.0.2.15/24 dev "$iface"; ip route replace default via 10.0.2.2; break; done; echo nameserver 10.0.2.3 > /etc/resolv.conf; python /tmp/paquetes.py / erofs-utils; fi; command -v mkfs.erofs',240)
    print('EMPAQUETANDO MENU Y SESION',flush=True)
    t=arch('set -e; root=/tmp/etapa/raiz; image=/tmp/etapa/grafito.erofs; mkfs.erofs --quiet --workers=2 -zlz4hc,level=8 -T 0 "$image" "$root"; fsck.erofs "$image"; mount -t erofs -o ro,loop "$image" /tmp/nuevo; for f in ULTRA-SISTEMA usr/local/libexec/ultra-sesion usr/local/libexec/ultra-hyprland usr/bin/Hyprland etc/ultra/hyprland.lua; do cmp "/tmp/instalado/$f" "/tmp/nuevo/$f"; done; for f in usr/local/libexec/ultra-menu usr/local/libexec/ultra-grafito-sesion usr/local/libexec/grafito/seat-supervisor.sh usr/local/libexec/grafito/native-editor.py usr/local/libexec/grafito/grafito-kms-lab; do cmp "$root/$f" "/tmp/nuevo/$f"; done; python /tmp/probar_menu.py /tmp/nuevo/usr/local/libexec/ultra-menu; n=$(stat -c %s "$image"); test "$n" -lt 4294967296; sum=$(sha256sum "$image" | cut -d " " -f1); dd if="$image" of=/dev/vdd bs=4M conv=fsync status=none; printf "IMAGEN-PC %s %s\n" "$n" "$sum"',1200)
    m=re.search(r'IMAGEN-PC (\d+) ([a-f0-9]{64})',t);assert m
    n=int(m[1]);h=hashlib.sha256();dest=out/'sistema-pc.erofs'
    with output.open('rb') as src,dest.open('xb') as dst:
        remaining=n
        while remaining:
            b=src.read(min(remaining,4*1024**2));assert b;h.update(b);dst.write(b);remaining-=len(b)
    assert h.hexdigest()==m[2]
    (out/'imagen.json').write_text(json.dumps(dict(bytes=n,sha256=m[2],base='efa41742186d58cb256ed86311d854b86cb0d7cc65635b7db1b1259e3a1a6138'),indent=2))
    print('EXPORT_VERIFIED',dest,m[2],flush=True)
finally:
    (out/'report-resume.txt').write_text('\n'.join(report),encoding='utf8')
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();slog.close()
