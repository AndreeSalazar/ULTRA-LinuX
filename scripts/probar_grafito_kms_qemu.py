#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""KMS test in snapshot-only ULTRA VM, no host GPU or storage."""
import argparse, hashlib, json, pathlib, re, socket, subprocess, tarfile, time
ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/'build').resolve()
p=argparse.ArgumentParser()
p.add_argument('--binary',required=True); p.add_argument('--base',required=True)
p.add_argument('--native-tests',help='Binary of native Wayland/Vulkan test'); p.add_argument('--seat',action='store_true',help='Seatd mediado sin modeset, solo VM')
p.add_argument('--modifiers',action='store_true',help='Consulta de formatos/modificadores sin modificar KMS')
p.add_argument('--gbm',action='store_true',help='EGL GBM directo, 3 frames, sin readback')
p.add_argument('--wayland-frame',help='Compositor Wayland ELF verificado; captura aislada de dos clientes reales')
p.add_argument('--vga',choices=('virtio','std'),default='virtio')
a=p.parse_args()
def verify(x,name):
    x=(ROOT/x).resolve()
    if not x.is_relative_to(BUILD) or x.name!=name or not x.is_file():raise ValueError(name)
    return x
binary=verify(a.binary,'grafito-kms-lab')
native=verify(a.native_tests,'grafito-native-tests') if a.native_tests else None
driver=BUILD/'vulkan-swrast-26.2.5-1-x86_64.pkg.tar.zst' if native else None
if driver: assert hashlib.sha256(driver.read_bytes()).hexdigest()=='e14837dfe51c29d8bdb29422b40daaafc2291908c4a6349a0e63addd09fa546b'
disk=verify(a.base,'prueba-gpt.img')
wayland=verify(a.wayland_frame,'grafito-wayland-lab') if a.wayland_frame else None
with disk.open('rb') as f:
    f.seek(512); assert f.read(8)==b'EFI PART'
out=BUILD/('grafito-kms-qemu-'+time.strftime('%Y%m%d-%H%M%S'));out.mkdir()
with tarfile.open(out/'probe.tar','x') as tf:
    i=tf.gettarinfo(str(binary),'tmp/grafito-kms-lab');i.mode=0o755;i.uid=i.gid=0
    with binary.open('rb') as f:tf.addfile(i,f)
    if a.seat:
        i=tf.gettarinfo(str(ROOT/'src/compositor-rust/kms-lab/seat-supervisor.sh'),'tmp/seat-supervisor.sh');i.mode=0o755;i.uid=i.gid=0
        with (ROOT/'src/compositor-rust/kms-lab/seat-supervisor.sh').open('rb') as f:tf.addfile(i,f)
    if native:
        for src,name in [(native,'tmp/grafito-native-tests'),(driver,'tmp/grafito-swrast.pkg.tar.zst'),(ROOT/'src/compositor-rust/wayland-lab/probe.py','tmp/probe.py'),(ROOT/'src/compositor-rust/wayland-lab/native-editor.py','tmp/native-editor.py')]:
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
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048','-kernel',str(BUILD/'gestion-pc/ULTRA.EFI'),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on','-drive',f'file={out/"probe.tar"},format=raw,if=virtio,readonly=on','-vga',a.vga,'-display','none','-nic','user,restrict=on','-no-reboot','-serial',f'tcp:127.0.0.1:{serial_port},server=on,wait=on','-qmp',f'tcp:127.0.0.1:{qmp_port},server=on,wait=off'],stdout=qlog,stderr=qlog,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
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
def cmd(s,seconds=70,check=True):
    global seq
    seq+=1;mark=f'KMS_CMD_{seq}:'
    c.sendall((s+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
    b=wait_for((mark+r'\d+\r?\n').encode(),seconds)
    t=b.decode(errors='replace').replace('\r','');report.append(t);print(t,flush=True)
    if check and not re.search(mark+r'0\n',t):raise RuntimeError('guest command failed')
    return t
try:
    c=connect(serial_port);c.settimeout(.3);wait_for(b'ultra:~#',120)
    cmd('stty -echo')
    cmd('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    cmd('ultra-entrar /usr/bin/bash -c "modprobe virtio_gpu || modprobe bochs || true; ls -l /dev/dri; cat /sys/class/dmi/id/product_name; cat /sys/class/dmi/id/sys_vendor"')
    cmd('ultra-entrar /usr/bin/bash -c "/tmp/grafito-kms-lab --inspect /dev/dri/card0"')
    if a.seat:
        import shlex
        guest='/usr/bin/bash /tmp/seat-supervisor.sh /tmp/grafito-kms-lab qemu'
        t=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(guest),45)
        assert 'GRAFITO_SEAT_ACQUIRED uid=1000' in t and 'KMS_ATOMIC_TEST_PASS' in t and 'no display changed' in t and 'GRAFITO_SEAT_RELEASE_PASS' in t and 'GRAFITO_SEAT_SUPERVISOR_RELEASE_PASS' in t and 'KMS_ROUTE connector=' in t and 'GRAFITO_DMA_BRIDGE_UNVERIFIED' in t and t.count('GRAFITO_DIRECT_SCANOUT fb_match=true')==3 and 'GRAFITO_VM_FLIP_PASS frames=8' in t and 'GRAFITO_LIVE_FLIPS count=8' in t and 'GRAFITO_DIRECT_RESTORE_PASS interrupted=false' in t and 'GRAFITO_DIRECT_RESTORE_PASS interrupted=true' in t and 'GRAFITO_VM_DIRECT_RECOVERY_PASS' in t
        cmd('ultra-entrar /usr/bin/bash -c "test ! -S /run/seatd.sock"')
        if native:
            guest='''set -e; icd=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name "lvp*json" | head -1); lib=""; if [ -z "$icd" ]; then r=$(mktemp -d /tmp/grafito-lvp.XXXXXX); chmod 755 "$r"; bsdtar -xf /tmp/grafito-swrast.pkg.tar.zst -C "$r"; lib="$r/usr/lib"; test -f "$lib/libvulkan_lvp.so"; icd="$r/lvp.json"; printf '{"file_format_version":"1.0.0","ICD":{"library_path":"%s/libvulkan_lvp.so","api_version":"1.3.0"}}' "$lib" > "$icd"; chmod 644 "$icd"; ldd "$lib/libvulkan_lvp.so"; fi; test -n "$icd"; /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin HOME=/tmp GRAFITO_TEST_CLIENT_DIR=/tmp GRAFITO_REAL_CLIENT_TEST=1 LD_LIBRARY_PATH="$lib" VK_DRIVER_FILES="$icd" /tmp/grafito-native-tests --ignored --nocapture --test-threads=1'''
            t=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(guest),120)
            assert 'GRAFITO_WAYLAND_VULKAN_PASS' in t and 'GRAFITO_GTK_WAYLAND_INPUT_PASS' in t and '2 passed; 0 failed' in t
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
