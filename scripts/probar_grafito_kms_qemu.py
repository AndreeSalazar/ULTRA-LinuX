#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""KMS test in snapshot-only ULTRA VM, no host GPU or storage."""
import argparse, base64, hashlib, json, pathlib, re, socket, subprocess, tarfile, time, struct, uuid, zlib
ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/'build').resolve()
p=argparse.ArgumentParser()
p.add_argument('--binary',required=True); p.add_argument('--base',required=True)
p.add_argument('--namespace-test',action='store_true'); p.add_argument('--package-menu',action='store_true'); p.add_argument('--menu-boot',action='store_true'); p.add_argument('--native-tests',help='Binary of native Wayland/Vulkan test'); p.add_argument('--seat',action='store_true',help='Seatd mediado sin modeset, solo VM')
p.add_argument('--font-test',help='Noto Color Emoji TTF verified in build; real Pango/Cairo and icon test')
p.add_argument('--xwayland-test',action='store_true',help='Native on-demand XWayland real Xlib, auth and cleanup')
p.add_argument('--wallpaper-test',action='store_true',help='Verify static Vulkan texture, client composition and one-time upload')
p.add_argument('--settings-capture',action='store_true',help='Export real GTK settings atlas in isolated VM')
p.add_argument('--settings-style',choices=('onix','eclipse'),default='onix')
p.add_argument('--settings-gallery',action='store_true',help='Capture additional real GTK settings tabs in same VM')
p.add_argument('--audio-fixture',action='store_true',help='Real isolated PipeWire null sink, no physical audio')
p.add_argument('--relative-test',action='store_true',help='Real relative pointer, lock and confine protocol test')
p.add_argument('--history-test',action='store_true',help='Actual Grafito clipboard history with disposable QEMU HOME')
p.add_argument('--transient-test',action='store_true',help='Prueba estricta de diálogos GTK encima de ventana fullscreen y maximizada')
p.add_argument('--modifiers',action='store_true',help='Consulta de formatos/modificadores sin modificar KMS')
p.add_argument('--gbm',action='store_true',help='EGL GBM directo, 3 frames, sin readback')
p.add_argument('--wayland-frame',help='Compositor Wayland ELF verificado; captura aislada de dos clientes reales')
p.add_argument('--vga',choices=('virtio','std'),default='virtio')
a=p.parse_args()
if a.settings_gallery and not (a.native_tests and a.seat and a.audio_fixture and a.settings_capture):p.error('--settings-gallery requires --native-tests --seat --audio-fixture --settings-capture')
if a.font_test and not (a.native_tests and a.seat):p.error('--font-test requires --native-tests and --seat')
if a.wallpaper_test and not (a.native_tests and a.seat):p.error('--wallpaper-test requires --native-tests and --seat')
if a.relative_test and not a.native_tests:p.error('--relative-test requires --native-tests')
if a.history_test and not (a.native_tests and a.seat):p.error('--history-test requires --native-tests --seat')
if a.transient_test and not a.native_tests:p.error('--transient-test requires --native-tests')
if a.xwayland_test and not (a.native_tests and a.seat and a.transient_test):p.error('--xwayland-test requires --seat --native-tests --transient-test')
def verify(x,name):
    x=(ROOT/x).resolve()
    if not x.is_relative_to(BUILD) or x.name!=name or not x.is_file():raise ValueError(name)
    return x
binary=verify(a.binary,'grafito-kms-lab')
native=verify(a.native_tests,'grafito-native-tests') if a.native_tests else None
font=verify(a.font_test,'NotoColorEmoji.ttf') if a.font_test else None
if font: assert hashlib.sha256(font.read_bytes()).hexdigest()=='15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44'
driver=BUILD/'vulkan-swrast-26.2.5-1-x86_64.pkg.tar.zst' if native else None
if driver: assert hashlib.sha256(driver.read_bytes()).hexdigest()=='e14837dfe51c29d8bdb29422b40daaafc2291908c4a6349a0e63addd09fa546b'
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
disk=verify(a.base,'base.erofs' if a.package_menu else 'sistema-pc.erofs' if a.menu_boot else 'prueba-gpt.img')
wayland=verify(a.wayland_frame,'grafito-wayland-lab') if a.wayland_frame else None
out=BUILD/('grafito-kms-qemu-'+time.strftime('%Y%m%d-%H%M%S'));out.mkdir()
if a.package_menu:
    assert a.seat and native
    with disk.open('rb') as f: assert hashlib.file_digest(f,'sha256').hexdigest()=='efa41742186d58cb256ed86311d854b86cb0d7cc65635b7db1b1259e3a1a6138'
    disk=gpt_from_erofs(disk,out/'prueba-gpt.img')
    kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
    assert hashlib.sha256(kernel.read_bytes()).hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
    stage=out/'etapa.qcow2'; output=out/'salida.raw'
    subprocess.run(['C:/Program Files/qemu/qemu-img.exe','create','-f','qcow2',str(stage),'24G'],check=True,creationflags=subprocess.CREATE_NO_WINDOW)
    with output.open('xb') as f:f.truncate(4*1024**3)
    extra=['-drive',f'file={stage},format=qcow2,if=virtio','-drive',f'file={output},format=raw,if=virtio']
    payload=out/'menu-payload.tar'
    with tarfile.open(payload,'x') as tf:
        for src,dst in [(ROOT/'src/rootfs/bin/ultra-menu','usr/local/libexec/ultra-menu'),(ROOT/'src/rootfs/bin/ultra-grafito-sesion','usr/local/libexec/ultra-grafito-sesion'),(ROOT/'src/compositor-rust/kms-lab/seat-supervisor.sh','usr/local/libexec/grafito/seat-supervisor.sh'),(ROOT/'src/compositor-rust/wayland-lab/native-editor.py','usr/local/libexec/grafito/native-editor.py'),(binary,'usr/local/libexec/grafito/grafito-kms-lab')]:
            i=tf.gettarinfo(str(src),dst);assert i.isreg();i.mode=0o755;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
elif a.menu_boot:
    disk=gpt_from_erofs(disk,out/'prueba-gpt.img');kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI';extra=[]
else:
    kernel=BUILD/'gestion-pc/ULTRA.EFI';extra=[]
with disk.open('rb') as f:
    f.seek(512); assert f.read(8)==b'EFI PART'
with tarfile.open(out/'probe.tar','x') as tf:
    i=tf.gettarinfo(str(binary),'tmp/grafito-kms-lab');i.mode=0o755;i.uid=i.gid=0
    with binary.open('rb') as f:tf.addfile(i,f)
    if a.seat:
        i=tf.gettarinfo(str(ROOT/'src/compositor-rust/kms-lab/seat-supervisor.sh'),'tmp/seat-supervisor.sh');i.mode=0o755;i.uid=i.gid=0
        with (ROOT/'src/compositor-rust/kms-lab/seat-supervisor.sh').open('rb') as f:tf.addfile(i,f)
    if native:
        for src,name in [(native,'tmp/grafito-native-tests'),(driver,'tmp/grafito-swrast.pkg.tar.zst'),(ROOT/'src/compositor-rust/wayland-lab/probe.py','tmp/probe.py'),(ROOT/'src/compositor-rust/wayland-lab/dock_probe.py','tmp/dock_probe.py'),(ROOT/'src/compositor-rust/wayland-lab/native-editor.py','tmp/native-editor.py')]:
            i=tf.gettarinfo(str(src),name);i.mode=0o755;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
    if font:
        for src,name in [(font,'tmp/grafito-font-assets/NotoColorEmoji.ttf'),(ROOT/'src/compositor-rust/wayland-lab/grafito-fonts.conf.in','tmp/grafito-fonts.conf.in'),(ROOT/'src/compositor-rust/wayland-lab/font_probe.py','tmp/font_probe.py')]:
            i=tf.gettarinfo(str(src),name);i.mode=0o644;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
    if a.xwayland_test:
        for name in ('x11_probe.py','xauth_probe.py','x11_fullscreen_probe.py','x11_clipboard_probe.py'):
            src=ROOT/'src/compositor-rust/wayland-lab'/name
            i=tf.gettarinfo(str(src),'tmp/'+name);i.mode=0o644;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
    if a.history_test:
        for src,name in [(ROOT/'scripts/probar_portapapeles_instalado.py','tmp/probar_portapapeles_instalado.py'),(ROOT/'scripts/probar_portapapeles.py','tmp/grafito-history-tests/scripts/probar_portapapeles.py'),(ROOT/'scripts/probar_portapapeles_vigilar.py','tmp/grafito-history-tests/scripts/probar_portapapeles_vigilar.py'),(ROOT/'src/rootfs/bin/ultra-portapapeles','tmp/grafito-history-tests/src/rootfs/bin/ultra-portapapeles')]:
            i=tf.gettarinfo(str(src),name);i.mode=0o644;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
    if a.audio_fixture:
        for src,name in [(ROOT/'scripts/probar_grafito_audio_pipewire_vm.sh','tmp/probar_grafito_audio_pipewire_vm.sh'),(ROOT/'src/rootfs/bin/ultra-sonido','tmp/ultra-sonido-053')]:
            i=tf.gettarinfo(str(src),name);i.mode=0o755;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
    if a.relative_test:
        source=ROOT/'src/compositor-rust/wayland-lab/relative_probe.py'
        i=tf.gettarinfo(str(source),'tmp/relative_probe.py');i.mode=0o644;i.uid=i.gid=0
        with source.open('rb') as f:tf.addfile(i,f)
    if a.transient_test:
        source=ROOT/'src/compositor-rust/wayland-lab/transient_probe.py'
        i=tf.gettarinfo(str(source),'tmp/transient_probe.py');i.mode=0o755;i.uid=i.gid=0
        with source.open('rb') as f:tf.addfile(i,f)
    if a.package_menu:
        for src,name in [(payload,'tmp/menu-payload.tar'),(ROOT/'scripts/probar_menu.py','tmp/probar_menu.py'),(BUILD/'gestion-pc/paquetes.py','tmp/paquetes.py')]:
            i=tf.gettarinfo(str(src),name);i.mode=0o755;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
    if wayland:
        for src,name in [(wayland,'tmp/grafito-wayland-lab'),(ROOT/'src/compositor-rust/wayland-lab/probe.py','tmp/probe.py')]:
            i=tf.gettarinfo(str(src),name);i.mode=0o755;i.uid=i.gid=0
            with src.open('rb') as f:tf.addfile(i,f)
def port():
    with socket.socket() as s:s.bind(('127.0.0.1',0));return s.getsockname()[1]
serial_port=port();qmp_port=port()
assert serial_port!=qmp_port
qlog=(out/'qemu.log').open('wb');slog=(out/'serial.log').open('wb')
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','4' if a.package_menu else '2','-m','4096' if a.package_menu else '2048','-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on','-drive',f'file={out/"probe.tar"},format=raw,if=virtio,readonly=on',*extra,'-vga',a.vga,'-display','none','-nic','user,model=virtio-net-pci' if a.package_menu else 'user,restrict=on','-no-reboot','-serial',f'tcp:127.0.0.1:{serial_port},server=on,wait=on','-qmp',f'tcp:127.0.0.1:{qmp_port},server=on,wait=off'],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
c=None;pending=b''; seq=0;report=[]
def connect(port):
    for _ in range(100):
        try:return socket.create_connection(('127.0.0.1',port),timeout=1)
        except OSError:
            if q.poll() is not None:raise RuntimeError('VM exited')
            time.sleep(.2)
    raise RuntimeError('connect timed out')
def wait_for(pattern,seconds=75):
    global pending
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        m=re.search(pattern,pending)
        if m:
            b=pending[:m.end()];pending=pending[m.end():];return b
        if q.poll() is not None:raise RuntimeError('VM exited')
        try:
            b=c.recv(65536)
            if not b:raise RuntimeError('serial EOF')
            slog.write(b);slog.flush();pending+=b
        except socket.timeout:pass
    raise RuntimeError(f'timeout: {pending[-2000:]!r}')
def cmd(s,seconds=70,check=True,quiet=False):
    global seq
    seq+=1;mark=f'KMS_CMD_{seq}:'
    c.sendall((s+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
    b=wait_for((mark+r'\d+\r?\n').encode(),seconds)
    t=b.decode(errors='replace').replace('\r','')
    if not quiet:report.append(t);print(t,flush=True)
    if check and not re.search(mark+r'0\n',t):raise RuntimeError('guest command failed')
    return t
try:
    c=connect(serial_port);c.settimeout(.3);wait_for(b'ultra:~#',120)
    cmd('stty -echo')
    if a.menu_boot:
        c.sendall(b'e\n')
        t=wait_for(b'Al cerrar Grafito o Hyprland',30).decode(errors='replace')
        print(t,flush=True);report.append(t)
        assert 'Grafito Vulkan / Wayland' in t and 'Hyprland NVIDIA (rescate y juegos)' in t and 'Hyprland automatico (rescate)' in t
        c.sendall(b'6\r')
        t=wait_for(b'ultra:~#',20).decode(errors='replace')
        print(t,flush=True);report.append(t)
        cmd("ultra-entrar /usr/bin/bash -c 'test -x /usr/local/libexec/grafito/grafito-kms-lab && test -x /usr/local/libexec/ultra-grafito-sesion'")
        report.append('GRAFITO_E_MENU_BOOT_PASS\n');print(report[-1],flush=True)
        raise SystemExit(0)
    cmd('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    cmd('ultra-entrar /usr/bin/bash -c "modprobe virtio_gpu || modprobe bochs || true; ls -l /dev/dri; cat /sys/class/dmi/id/product_name; cat /sys/class/dmi/id/sys_vendor"')
    cmd('ultra-entrar /usr/bin/bash -c "/tmp/grafito-kms-lab --inspect /dev/dri/card0"')
    if a.namespace_test:
        import shlex
        priv='/usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all'
        test=priv+' /usr/bin/unshare --user --map-root-user /usr/bin/true'
        t=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(test),20,check=False)
        assert re.search(r'KMS_CMD_\d+:[1-9]\d*\n',t), 'chroot unexpectedly permitted userns'
        t=cmd("/bin/ultra-raiz /arch /usr/bin/bash -c "+shlex.quote(test+" && echo GRAFITO_USERNS_PIVOT_PASS"),20)
        assert 'GRAFITO_USERNS_PIVOT_PASS' in t
        # Inspect real Chromium renderer security in the isolated guest, rather
        # than assuming a headless page load will complete without a desktop.
        guest = """set -eu
test -x /opt/brave/brave
r=$(mktemp -d /tmp/grafito-brave-qemu.XXXXXX)
chown ultra:ultra "$r"; chmod 700 "$r"
""" + priv + """ /usr/bin/env -i PATH=/usr/bin HOME="$r" XDG_RUNTIME_DIR="$r" /usr/bin/dbus-run-session -- /usr/bin/timeout -k 3s 22s /opt/brave/brave --headless --disable-gpu --disable-dev-shm-usage --disable-background-networking --disable-component-update --no-first-run --no-default-browser-check --user-data-dir="$r/profile" about:blank > "$r/brave.log" 2>&1 &
p=$!
ok=0
for i in $(seq 1 100); do
  for f in /proc/[0-9]*/cmdline; do
    grep -aqF -- '$r/profile' "$f" || grep -aqF -- "$r/profile" "$f" || continue
    grep -aqF -- '--type=renderer' "$f" || continue
    status=${f%/cmdline}/status
    if awk '/^Seccomp:/ {s=$2} /^NoNewPrivs:/ {n=$2} /^NSpid:/ {p=NF-1} END {exit !(s==2 && n==1 && p>=2)}' "$status"; then
      grep -E '^(Uid|NSpid|NoNewPrivs|Seccomp):' "$status"
      echo GRAFITO_BRAVE_RENDERER_SANDBOX_PASS; ok=1; break
    fi
  done
  [ "$ok" = 0 ] || break
  kill -0 "$p" 2>/dev/null || break
  sleep .15
done
wait "$p" || true
tail -n 12 "$r/brave.log"
test "$ok" = 1
"""
        t=cmd("/bin/ultra-raiz /arch /usr/bin/bash -c "+shlex.quote(guest),60)
        assert 'GRAFITO_BRAVE_RENDERER_SANDBOX_PASS' in t and 'FATAL:sandbox' not in t
    if a.seat:
        import shlex
        guest='/usr/bin/bash /tmp/seat-supervisor.sh /tmp/grafito-kms-lab qemu'
        t=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(guest),45)
        assert 'GRAFITO_SEAT_ACQUIRED uid=1000' in t and 'KMS_ATOMIC_TEST_PASS' in t and 'no display changed' in t and 'GRAFITO_SEAT_RELEASE_PASS' in t and 'GRAFITO_SEAT_SUPERVISOR_RELEASE_PASS' in t and 'KMS_ROUTE connector=' in t and 'GRAFITO_DMA_BRIDGE_UNVERIFIED' in t and t.count('GRAFITO_DIRECT_SCANOUT fb_match=true')==3 and 'GRAFITO_VM_FLIP_PASS frames=8' in t and 'GRAFITO_SESSION_UNTIMED' in t and 'GRAFITO_LIVE_FLIPS count=8' in t and 'GRAFITO_DIRECT_RESTORE_PASS interrupted=false' in t and 'GRAFITO_DIRECT_RESTORE_PASS interrupted=true' in t and 'GRAFITO_VM_DIRECT_RECOVERY_PASS' in t and 'GRAFITO_DBUS_ENV_SPLIT_PASS' in t and 'GRAFITO_STARTUP_STAGE stage=first_modeset' in t and 'GRAFITO_STARTUP_STAGE stage=first_flip' in t
        cmd('ultra-entrar /usr/bin/bash -c "test ! -S /run/seatd.sock"')
        if font:
            guest="set -eu; sed 's|@GRAFITO_ASSET_DIR@|/tmp/grafito-font-assets|g' /tmp/grafito-fonts.conf.in > /tmp/grafito-fonts.conf; chmod 644 /tmp/grafito-fonts.conf; /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin HOME=/tmp FONTCONFIG_FILE=/tmp/grafito-fonts.conf /usr/bin/python /tmp/font_probe.py"
            t=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(guest),60)
            assert 'GRAFITO_EMOJI_FONT_PASS cases=5 spanish=true fallback=true' in t
        if a.audio_fixture:
            audio_guest='GRAFITO_AUDIO_FIXTURE_VM=1 GRAFITO_AUDIO_HELPER=/tmp/ultra-sonido-053 /usr/bin/bash /tmp/probar_grafito_audio_pipewire_vm.sh'
            if a.settings_gallery:audio_guest='GRAFITO_AUDIO_UI_TEST=1 '+audio_guest
            audio_result=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(audio_guest),100,check=False)
            if 'GRAFITO_AUDIO_PIPEWIRE_SKIP' not in audio_result:
                assert 'GRAFITO_AUDIO_PIPEWIRE_PASS real_null_sink=true manual_500=true master_cap=true mute=true no_playback=true' in audio_result
                if a.settings_gallery:assert 'GRAFITO_AUDIO_UI_ATLAS_CAPTURE_PASS' in audio_result
        if a.xwayland_test:
            cmd("ultra-entrar /usr/bin/bash -c 'command -v Xwayland; test ! -e /tmp/.X11-unix/X90; test ! -e /tmp/.X90-lock; install -d -m 1777 -o 0 -g 0 /tmp/.X11-unix'")
        if native:
            guest='''set -e; icd=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name "lvp*json" | head -1); lib=""; if [ -z "$icd" ]; then r=$(mktemp -d /tmp/grafito-lvp.XXXXXX); chmod 755 "$r"; bsdtar -xf /tmp/grafito-swrast.pkg.tar.zst -C "$r"; lib="$r/usr/lib"; test -f "$lib/libvulkan_lvp.so"; icd="$r/lvp.json"; printf '{"file_format_version":"1.0.0","ICD":{"library_path":"%s/libvulkan_lvp.so","api_version":"1.3.0"}}' "$lib" > "$icd"; chmod 644 "$icd"; ldd "$lib/libvulkan_lvp.so"; fi; test -n "$icd"; /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin HOME=/tmp GRAFITO_TEST_CLIENT_DIR=/tmp GRAFITO_REAL_CLIENT_TEST=1 LD_LIBRARY_PATH="$lib" VK_DRIVER_FILES="$icd" /tmp/grafito-native-tests --ignored --nocapture --test-threads=1'''
            if a.xwayland_test:guest=guest.replace('GRAFITO_TEST_CLIENT_DIR=/tmp','GRAFITO_X11_WRAPPER=/tmp/grafito-kms-lab GRAFITO_TEST_CLIENT_DIR=/tmp')
            if font:guest=guest.replace('PATH=/usr/bin HOME=/tmp GRAFITO_TEST_CLIENT_DIR=', 'PATH=/usr/bin HOME=/tmp FONTCONFIG_FILE=/tmp/grafito-fonts.conf GRAFITO_TEST_CLIENT_DIR=')
            if a.history_test:
                history='set -eu; test -x /usr/local/bin/ultra-portapapeles-vigilar; test -x /usr/local/bin/ultra-portapapeles; /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/local/bin:/usr/bin HOME=/tmp /usr/bin/python3 /tmp/grafito-history-tests/scripts/probar_portapapeles.py; /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/local/bin:/usr/bin HOME=/tmp /usr/bin/python3 /tmp/grafito-history-tests/scripts/probar_portapapeles_vigilar.py'
                unit=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(history),70)
                assert 'Ran 9 tests' in unit and 'Ran 3 tests' in unit and not 'skipped=' in unit
                guest=guest.replace('GRAFITO_TEST_CLIENT_DIR=/tmp','GRAFITO_TEST_HISTORY=1 GRAFITO_TEST_CLIENT_DIR=/tmp')
            if a.settings_capture:guest=guest.replace('GRAFITO_TEST_CLIENT_DIR=/tmp',f'GRAFITO_TEST_SETTINGS_STYLE={a.settings_style} GRAFITO_TEST_SETTINGS_PNG=/tmp/grafito-settings-shot.png GRAFITO_TEST_CLIENT_DIR=/tmp')
            gallery_guest=guest
            t=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(guest),150 if a.history_test else 120)
            if a.settings_capture:
                assert 'GRAFITO_SETTINGS_ATLAS_PASS' in t
                code="import base64,zlib,pathlib; p=pathlib.Path('/tmp/grafito-settings-shot.png'); assert p.stat().st_size<5*1024*1024; print('GRAFITO_PNG:'+base64.b64encode(zlib.compress(p.read_bytes(),9)).decode())"
                encoded=cmd("ultra-entrar /usr/bin/python -c "+shlex.quote(code),120,quiet=True)
                m=re.search(r'GRAFITO_PNG:([A-Za-z0-9+/=]+)',encoded);assert m
                raw=zlib.decompress(base64.b64decode(m[1],validate=True));assert raw.startswith(b'\x89PNG\r\n\x1a\n') and len(raw)<5*1024*1024
                (out/'settings-gtk.png').write_bytes(raw);print('GRAFITO_SETTINGS_PNG_EXPORTED',flush=True)
            if a.settings_gallery:
                def export_page(page,source):
                    code=f"import base64,zlib,pathlib; p=pathlib.Path({source!r}); assert p.stat().st_size<5*1024*1024; print('GRAFITO_PNG:'+base64.b64encode(zlib.compress(p.read_bytes(),9)).decode())"
                    encoded=cmd("ultra-entrar /usr/bin/python -c "+shlex.quote(code),120,quiet=True)
                    m=re.search(r'GRAFITO_PNG:([A-Za-z0-9+/=]+)',encoded);assert m
                    raw=zlib.decompress(base64.b64decode(m[1],validate=True));assert raw.startswith(b'\x89PNG\r\n\x1a\n') and len(raw)<5*1024*1024
                    (out/f'settings-{page}.png').write_bytes(raw);print('GRAFITO_GALLERY_EXPORTED '+page,flush=True)
                if 'GRAFITO_AUDIO_UI_ATLAS_CAPTURE_PASS' in audio_result:export_page('audio','/tmp/grafito-settings-audio.png')
                for page in ('look','notifications','pointer'):
                    spec=gallery_guest.replace('GRAFITO_TEST_SETTINGS_PNG=/tmp/grafito-settings-shot.png',f'GRAFITO_TEST_SETTINGS_PAGE={page} GRAFITO_TEST_SETTINGS_PNG=/tmp/grafito-settings-{page}.png').replace('--ignored --nocapture --test-threads=1','--ignored --exact vulkan_bridge::native_gtk_editor_input --nocapture --test-threads=1')
                    test=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(spec),90)
                    assert 'GRAFITO_SETTINGS_ATLAS_PASS' in test and '1 passed; 0 failed' in test
                    export_page(page,f'/tmp/grafito-settings-{page}.png')
            if a.history_test:assert 'GRAFITO_HISTORY_REAL_PASS text_png=true pins=true pause=true permissions=true two_watchers_reaped=true scope=private_qemu_home' in t
            assert 'GRAFITO_SCREENSHOT_CLIPBOARD_PASS replaced_two_images=true exact_png=true repeated_paste=true file_unlinked=true app_copy_restored=true scope=private_wayland' in t
            assert 'GRAFITO_REAL_NOTIFICATION_PASS dbus=true layer=true alpha=true crop=true dismissed=true' in t
            assert 'GRAFITO_OPAQUE_COVER_PASS' in t and 'GRAFITO_CURSOR_STABLE_PASS' in t
            m=re.search(r'GRAFITO_CURSOR_CACHE_PASS uploaded_bytes=(\d+)(?: vertices=(\d+))?\s*$',t,re.M)
            # Legacy procedural cursor had six vertices. The theme path reports its actual
            # vertex count; the Rust test already asserts cursor-only update and exact delta.
            assert m and ((m[2] is None and int(m[1])==168) or (m[2] is not None and 0<int(m[2])<=64*64*6 and int(m[1])==28*int(m[2]))),m
            if a.wallpaper_test:
                assert t.count('GRAFITO_WALLPAPER_UPLOAD_PASS uploads=1 staging_released=true cpu_pixels_released=true')==1 and 'GRAFITO_WALLPAPER_COMPOSITION_PASS background=true clients=true reuse=true' in t
            if a.xwayland_test:assert 'GRAFITO_EXPLORER_GAME_PASS fullscreen_preserved=true visible_after_release=true cleanup=true' in t
            assert 'GRAFITO_WAYLAND_VULKAN_PASS' in t and 'GRAFITO_GTK_WAYLAND_INPUT_PASS' in t and f'{(7 if a.xwayland_test else 5 if a.transient_test else 4)+int(a.relative_test)+2} passed; 0 failed' in t and 'GRAFITO_REAL_DECORATION_PASS' in t and 'GRAFITO_REAL_CLIPBOARD_PASS' in t and 'GRAFITO_REAL_SETTINGS_PASS' in t and 'GRAFITO_REAL_DOCK_PASS' in t and 'GRAFITO_CLIENT_VIEWPORT_PASS' in t and 'GRAFITO_NATIVE_1080P_PASS' in t and 'GRAFITO_REAL_GESTURES_PASS' in t and 'GRAFITO_SHM_CACHE_PASS' in t
            if a.relative_test:
                assert 'GRAFITO_RELATIVE_POINTER_PASS mode=lock raw_before_clamp=true focus_release=true' in t
                assert 'GRAFITO_RELATIVE_POINTER_PASS mode=confine raw_before_clamp=true focus_release=true' in t
            if a.transient_test:assert 'GRAFITO_REAL_TRANSIENT_PASS fullscreen=true maximized=true child_centered=true unrelated_hidden=true restored=true' in t
            if a.xwayland_test:
                assert 'GRAFITO_X11_CHANNEL_DRAIN_TIMEOUT' not in t
                assert 'GRAFITO_NATIVE_X11_FULLSCREEN_PASS game_visible=true steam_hidden=true inactive_workspace=true focus_restored=true' in t
                assert 'GRAFITO_X11_CLIPBOARD_PASS two_way_utf8=true background_denied=true owner_clear=true native_survives_restart=true scope=synthetic' in t
                assert re.search(r'GRAFITO_NATIVE_X11_DEMAND_PASS pixels=\d+ authenticated=true wrong_cookie_denied=true tcp_absent=true x_unmap=true cleanup=true restart=true wayland_survives=true scope=software',t)
                cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote("for i in $(seq 1 50); do if [ ! -e /tmp/.X11-unix/X90 ] && [ ! -e /tmp/.X90-lock ] && ! pgrep -x Xwayland >/dev/null; then echo GRAFITO_NATIVE_X11_SOCKET_GONE; exit 0; fi; sleep .1; done; ls -l /tmp/.X11-unix/X90 /tmp/.X90-lock; cat /tmp/.X90-lock 2>/dev/null; ps -eo pid,comm | grep -i Xwayland; exit 1"),15)

        if a.package_menu:
            print('PREPARANDO IMAGEN EROFS AISLADA',flush=True)
            def arch(guest,seconds=90):return cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(guest),seconds)
            t=arch('set -e; mkdir -p /tmp/etapa /tmp/instalado /tmp/nuevo; mkfs.ext4 -F -q /dev/vdc; mount /dev/vdc /tmp/etapa; mount -t erofs -o ro /dev/vda1 /tmp/instalado; test -s /tmp/instalado/ULTRA-SISTEMA; sha256sum /dev/vda1',60)
            assert 'efa41742186d58cb256ed86311d854b86cb0d7cc65635b7db1b1259e3a1a6138' in t
            arch('set -e; mkdir /tmp/etapa/raiz; cp -a /tmp/instalado/. /tmp/etapa/raiz/; tar -xf /tmp/menu-payload.tar -C /tmp/etapa/raiz; bash -n /tmp/etapa/raiz/usr/local/libexec/ultra-menu; bash -n /tmp/etapa/raiz/usr/local/libexec/ultra-grafito-sesion; bash -n /tmp/etapa/raiz/usr/local/libexec/grafito/seat-supervisor.sh; python /tmp/probar_menu.py /tmp/etapa/raiz/usr/local/libexec/ultra-menu',240)
            arch('if ! command -v mkfs.erofs >/dev/null; then for p in /sys/class/net/*; do iface=${p##*/}; [ "$iface" = lo ] && continue; ip link set "$iface" up; ip addr replace 10.0.2.15/24 dev "$iface"; ip route replace default via 10.0.2.2; break; done; echo nameserver 10.0.2.3 > /etc/resolv.conf; python /tmp/paquetes.py / erofs-utils; fi; command -v mkfs.erofs',240)
            print('EMPAQUETANDO SOLO MENU Y SESION',flush=True)
            t=arch('set -e; root=/tmp/etapa/raiz; image=/tmp/etapa/grafito.erofs; mkfs.erofs --quiet --workers=4 -zlz4hc,level=8 -T 0 "$image" "$root"; fsck.erofs "$image"; mount -t erofs -o ro,loop "$image" /tmp/nuevo; for f in ULTRA-SISTEMA usr/local/libexec/ultra-sesion usr/local/libexec/ultra-hyprland usr/bin/Hyprland etc/ultra/hyprland.lua; do cmp "/tmp/instalado/$f" "/tmp/nuevo/$f"; done; for f in usr/local/libexec/ultra-menu usr/local/libexec/ultra-grafito-sesion usr/local/libexec/grafito/seat-supervisor.sh usr/local/libexec/grafito/native-editor.py usr/local/libexec/grafito/grafito-kms-lab; do cmp "$root/$f" "/tmp/nuevo/$f"; done; python /tmp/probar_menu.py /tmp/nuevo/usr/local/libexec/ultra-menu; n=$(stat -c %s "$image"); test "$n" -lt 4294967296; sum=$(sha256sum "$image" | cut -d " " -f1); dd if="$image" of=/dev/vdd bs=4M conv=fsync status=none; printf "IMAGEN-PC %s %s\n" "$n" "$sum"',1200)
            m=re.search(r'IMAGEN-PC (\d+) ([a-f0-9]{64})',t);assert m
            n=int(m[1]);h=hashlib.sha256();dest=out/'sistema-pc.erofs'
            with output.open('rb') as src,dest.open('xb') as dst:
                remaining=n
                while remaining:
                    b=src.read(min(remaining,4*1024**2));assert b;h.update(b);dst.write(b);remaining-=len(b)
            assert h.hexdigest()==m[2]
            (out/'imagen.json').write_text(json.dumps(dict(bytes=n,sha256=m[2],base='efa41742186d58cb256ed86311d854b86cb0d7cc65635b7db1b1259e3a1a6138'),indent=2))
            print('EXPORT_VERIFIED',dest,m[2],flush=True)
        report.append('GRAFITO_SEAT_VM_PASS (bounded modeset, restored)\n')
        print(report[-1],flush=True)
        raise SystemExit(0)
    if a.modifiers:
        t=cmd('ultra-entrar /usr/bin/bash -c "/tmp/grafito-kms-lab --format-modifiers /dev/dri/card0"',check=False)
        if 'KMS_MODIFIERS count=' in t:
            assert re.search(r'KMS_MODIFIER plane=\d+ crtc=\d+ fourcc=(XR24|XB24) modifier=0x[0-9a-f]{16} mode=\d+x\d+',t)
            assert re.search(r'KMS_CMD_\d+:0\n',t)
            report.append('KMS_MODIFIERS_VM_PASS\n')
        else:
            assert 'KMS FAIL:' in t and re.search(r'KMS_CMD_\d+:1\n',t)
            report.append('KMS_MODIFIERS_VM_UNAVAILABLE (no fabricated modifiers)\n')
        print(report[-1],flush=True)
        raise SystemExit(0)
    cmd('ultra-entrar /usr/bin/bash -c "/tmp/grafito-kms-lab --test-only /dev/dri/card0"')
    if wayland:
        import shlex
        cmd("ultra-entrar /usr/bin/install -d -m 700 -o 1000 -g 1000 /tmp/kms-wayland")
        guest="""set -eu
cd /tmp/kms-wayland
export XDG_RUNTIME_DIR=$PWD
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 14 --capture-on-request > server.log 2>&1 &
server=$!
for i in $(seq 1 50); do test -S grafito-lab && break; sleep .1; done
test -S grafito-lab
python -B /tmp/probe.py 33ccff cyan.ok &
a=$!
python -B /tmp/probe.py c77dff violet.ok &
b=$!
for i in $(seq 1 60); do test -f cyan.ok && test -f violet.ok && break; sleep .1; done
test -f cyan.ok && test -f violet.ok
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
wait "$a";wait "$b";wait "$server"
cat server.log
sha256sum frame.ppm
"""
        cmd("ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/bash -c "+shlex.quote(guest),35)
    # Run only on disposable VM; screenshot via QMP during the four-second hold.
    if a.gbm:
        c.sendall(b'ultra-entrar /usr/bin/bash -c "__EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json /tmp/grafito-kms-lab --vm-gbm /dev/dri/card0"; printf "\\nKMS_PRESENT_STATUS:%s\\n" "$?"\n')
    elif wayland:
        c.sendall(b'ultra-entrar /usr/bin/bash -c "/tmp/grafito-kms-lab --vm-frame /dev/dri/card0 /tmp/kms-wayland/frame.ppm"; printf "\\nKMS_PRESENT_STATUS:%s\\n" "$?"\n')
    else:
        c.sendall(b'ultra-entrar /usr/bin/bash -c "/tmp/grafito-kms-lab --vm-present /dev/dri/card0"; printf "\\nKMS_PRESENT_STATUS:%s\\n" "$?"\n')
    b=wait_for(rb'KMS_VM_PRESENT scanout_fb_match=true[^\n]*\n|KMS_PRESENT_STATUS:[1-9][0-9]*\r?\n',45)
    if b'KMS_VM_PRESENT scanout_fb_match=true' not in b:
        report.append(b.decode(errors='replace'));raise RuntimeError(b.decode(errors='replace'))
    report.append(b.decode(errors='replace').replace('\r',''))
    with connect(qmp_port) as s:
        s.settimeout(2);f=s.makefile('rwb');f.readline()
        def qmp(o):
            f.write(json.dumps(o).encode()+b'\n');f.flush()
            while True:
                r=json.loads(f.readline())
                if 'return' in r:return r['return']
                if 'error' in r:raise RuntimeError(r['error'])
        qmp({'execute':'qmp_capabilities'})
        qmp({'execute':'screendump','arguments':{'filename':str(out/'scanout.ppm')}})
    t=wait_for(rb'KMS_PRESENT_STATUS:\d+\r?\n',20).decode(errors='replace').replace('\r','');report.append(t);print(t,flush=True)
    assert 'KMS_VM_RESTORE_PASS' in t and 'KMS_CLEANUP_PASS' in t and 'KMS_PRESENT_STATUS:0' in t
    if a.gbm:
        assert 'gbm_frames=3 no_readback=true' in ''.join(report)
        assert len(re.findall(r'GBM_SCANOUT seq=[012]', ''.join(report)))==3
        assert 'GBM_CLEANUP_PASS' in t
    # QEMU screendump is not the application buffer: it is the virtual display.
    ppm=(out/'scanout.ppm').read_bytes();header=ppm.split(b'\n',3);assert header[0]==b'P6'
    w,h=map(int,header[1].split());raw=header[3]
    assert len(raw)==w*h*3
    if wayland:
        assert (w,h)==(1280,800)
        counts=[sum(raw[i:i+3]==bytes.fromhex(color) for i in range(0,len(raw),3)) for color in ('33ccff','c77dff')]
        assert counts==[32000,32000],counts
        import hashlib
        cropped=b'P6\n1280 720\n255\n'+raw[40*w*3:760*w*3]
        sha=hashlib.sha256(cropped).hexdigest()
        # Exact pixel equality between guest capture and QMP scanout region.
        assert any(sha in x for x in report),sha
        report.append(f'KMS_WAYLAND_EXACT_SHA {sha}\n')
    else:
        counts=[sum(raw[i:i+3]==bytes.fromhex(color) for i in range(0,len(raw),3)) for color in ('39d1e5','9d75e5','161b21','21272d')]
        assert min(counts)>1000,counts
    report.append(f'QMP_SCANOUT_PIXELS {w}x{h} {counts}\nKMS_VM_PASS\n')
    print(report[-1],flush=True)
finally:
    (out/'report.txt').write_text(''.join(report),encoding='utf-8')
    if c:c.close()
    if q.poll() is None:q.terminate()
    try:q.wait(timeout=10)
    except subprocess.TimeoutExpired:q.kill();q.wait()
    qlog.close();slog.close()
