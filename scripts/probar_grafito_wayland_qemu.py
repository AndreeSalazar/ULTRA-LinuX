#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Run Grafito's private headless Wayland test in ULTRA's synthetic QEMU disk."""
import argparse
import base64
import hashlib
import json
import math
import statistics
import pathlib
import re
import shlex
import socket
import subprocess
import tarfile
import time
import zlib
import struct

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/'build').resolve()
ap=argparse.ArgumentParser()
ap.add_argument('--base',required=True)
ap.add_argument('--binary',required=True)
ap.add_argument('--metal-preflight',action='store_true',help='Verifica rechazo METAL dentro de QEMU antes del banco Wayland')
ap.add_argument('--egl',action='store_true',help='Prueba backend EGL offscreen; no implica GPU fisica')
ap.add_argument('--x11-crash',action='store_true',help='Falla deliberada solo del XWayland propio de la VM')
ap.add_argument('--x11-input',action='store_true',help='Prueba foco, entrada y cierre ICCCM X11 reales')
ap.add_argument('--xwayland',action='store_true',help='Prueba X11 real y Wayland coexistentes en VM aislada')
ap.add_argument('--gtk',action='store_true',help='Prueba entrada sintética y cliente GTK3 real')
ap.add_argument('--latency',action='store_true',help='Mide 24 eventos hasta el render del cliente GTK')
ap.add_argument('--windows',action='store_true',help='Prueba atajos sobre dos clientes reales')
ap.add_argument('--desktop',action='store_true',help='Prueba barra layer-shell, cabina y panel audio GTK real')
ap.add_argument('--vulkan-driver',help='Paquete oficial lavapipe fijado, con .sig, extraido en /tmp de QEMU')
ap.add_argument('--vulkan',help='Cliente Vulkan WSI nativo para banco QEMU (ELF en build/)')
ap.add_argument('--audio',help='Binario de mezclador para salida virtual PipeWire en el banco de ventanas')
args=ap.parse_args()
if args.x11_input or args.x11_crash: args.xwayland=True
if args.x11_input and args.x11_crash: ap.error('choose one X11 test')
if args.latency:args.gtk=True
if sum((args.windows,args.desktop,args.gtk,args.xwayland,bool(args.vulkan)))>1:ap.error('choose one mode')
if args.desktop and not args.audio:ap.error('--desktop requires virtual audio binary')
if args.audio and not (args.windows or args.desktop):ap.error('--audio requiere --windows o --desktop')
def checked(path, name):
    p=(ROOT/path).resolve()
    if not p.is_relative_to(BUILD) or not p.is_file() or p.name!=name:
        raise ValueError('Se requiere artefacto de laboratorio local en build/')
    return p
disk=checked(args.base,'prueba-gpt.img')
binary=checked(args.binary,'grafito-wayland-lab')
audio=checked(args.audio,'grafito-audio') if args.audio else None
vulkan=checked(args.vulkan,'grafito-vivo-vulkan-032') if args.vulkan else None
driver=checked(args.vulkan_driver,'vulkan-swrast-26.2.5-1-x86_64.pkg.tar.zst') if args.vulkan_driver else None
signature=checked(str(driver)+'.sig','vulkan-swrast-26.2.5-1-x86_64.pkg.tar.zst.sig') if driver else None
if driver and not vulkan:ap.error('--vulkan-driver requires --vulkan')
if driver:
    # Official Arch archive package verified with GPG VALIDSIG
    # 83BC8889351B5DEBBB68416EB8AC08600F108CDF; Arch developer fingerprint.
    # Pin both exact files since the guest has no pacman-key.
    for path,sha in [(driver,'e14837dfe51c29d8bdb29422b40daaafc2291908c4a6349a0e63addd09fa546b'),(signature,'54a48ed17ffad22d4fe77fede37b235475f4292fca5ef582b7cb71d79e906578')]:
        with path.open('rb') as f:
            if hashlib.file_digest(f,'sha256').hexdigest()!=sha:raise ValueError('Driver package or signature mismatch')

with disk.open('rb') as f:
    f.seek(512)
    if f.read(8)!=b'EFI PART':raise ValueError('GPT ausente')
with binary.open('rb') as f:
    if f.read(4)!=b'\x7fELF':raise ValueError('ELF ausente')
directory=BUILD/('grafito-qemu-'+time.strftime('%Y%m%d-%H%M%S'))
directory.mkdir()
bundle=directory/'probe.tar'
with tarfile.open(bundle,'x') as tar:
    files=[('tmp/grafito-wayland-lab',binary),('tmp/grafito-probe.py',ROOT/'src/compositor-rust/wayland-lab/probe.py')]
    if args.metal_preflight: files.append(('tmp/grafito-metal.py',ROOT/'scripts/grafito_metal.py'))
    if args.x11_crash: files.append(('tmp/grafito-x11-crash-probe.py',ROOT/'src/compositor-rust/wayland-lab/x11_crash_probe.py'))
    if args.x11_input: files.append(('tmp/grafito-x11-input-probe.py',ROOT/'src/compositor-rust/wayland-lab/x11_input_probe.py'))
    if args.xwayland: files.append(('tmp/grafito-xauth-probe.py',ROOT/'src/compositor-rust/wayland-lab/xauth_probe.py'))
    if args.xwayland: files.append(('tmp/grafito-x11-probe.py',ROOT/'src/compositor-rust/wayland-lab/x11_probe.py'))
    if audio:files.append(('usr/local/bin/grafito-audio',audio))
    if vulkan:files.append(('tmp/grafito-vulkan',vulkan))
    if driver:files.extend([('tmp/grafito-swrast.pkg.tar.zst',driver),('tmp/grafito-swrast.pkg.tar.zst.sig',signature)])
    if args.desktop:files.append(('tmp/grafito-desktop-lab.py',ROOT/'src/compositor-rust/wayland-lab/desktop_lab.py'))
    if args.gtk:files.append(('tmp/grafito-gtk-probe.py',ROOT/'src/compositor-rust/wayland-lab/gtk_probe.py'))
    for dest,src in files:
        info=tar.gettarinfo(str(src),dest)
        if not info.isreg():raise ValueError('Entrada no regular')
        info.uid=0;info.gid=0;info.mode=0o755
        with src.open('rb') as f:tar.addfile(info,f)
with socket.socket() as s:
    s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qexe=pathlib.Path('C:/Program Files/qemu/qemu-system-x86_64.exe')
log=(directory/'qemu.log').open('wb')
serial=(directory/'serial.log').open('wb')
q=subprocess.Popen([str(qexe),'-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048',
    '-kernel',str(BUILD/'gestion-pc/ULTRA.EFI'),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
    '-drive',f'file={bundle},format=raw,if=virtio,readonly=on','-display','none','-nic','user,restrict=on',
    '-no-reboot','-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],
    stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
pending=b'';c=None;seq=0
def wait_for(regex,limit=90):
    global pending
    end=time.monotonic()+limit
    while time.monotonic()<end:
        match=re.search(regex,pending)
        if match:
            out=pending[:match.start()];pending=pending[match.end():]
            return out,match
        if q.poll() is not None:raise RuntimeError('QEMU salio')
        try:
            data=c.recv(65536)
            if not data:raise RuntimeError('Serial EOF')
            serial.write(data);serial.flush();pending+=data
        except socket.timeout:pass
    raise RuntimeError(f'No respuesta: {pending[-500:]!r}')
def command(line,limit=60):
    global seq
    seq+=1
    c.sendall((line+f"; printf '\\nGRAFITO-BANCO-{seq}:%s\\n' \"$?\"\n").encode())
    out,match=wait_for(fr'\r?\nGRAFITO-BANCO-{seq}:(\d+)\r?\n'.encode(),limit)
    if int(match[1]):raise RuntimeError(out[-4000:].decode(errors='replace'))
    return out.decode(errors='replace')
def png(path,ppm):
    header=b'P6\n1280 720\n255\n'
    if not ppm.startswith(header):raise ValueError('PPM invalido')
    pixels=ppm[len(header):];assert len(pixels)==1280*720*3
    def chunk(t,d):return struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    rows=b''.join(b'\0'+pixels[i:i+3840] for i in range(0,len(pixels),3840))
    path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',1280,720,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(rows,9))+chunk(b'IEND',b''))
try:
    for _ in range(100):
        try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
        except OSError:
            if q.poll() is not None:raise RuntimeError('QEMU no arranco')
            time.sleep(.2)
    else:raise RuntimeError('Serial no disponible')
    c.settimeout(.5);wait_for(b'ultra:~#',120)
    print('BOOT OK',flush=True)
    command('stty -echo')
    command('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    command("ultra-entrar /usr/bin/bash -c 'install -d -m 700 -o 1000 -g 1000 /tmp/grafito-test; ldd /tmp/grafito-wayland-lab'")
    metal_report=""

    if args.metal_preflight:
        metal_report=command("ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups /usr/bin/bash -c "+shlex.quote("python -B /tmp/grafito-metal.py --self-test && (python -B /tmp/grafito-metal.py > /tmp/grafito-test/metal.log 2>&1; test $? -eq 1) && grep -F 'Perfil METAL rechazado: hipervisor detectado' /tmp/grafito-test/metal.log"))
        print(metal_report,flush=True)
    guest="""set -eu
cd /tmp/grafito-test
export XDG_RUNTIME_DIR=$PWD
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 18 --capture-on-request > server.log 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for i in $(seq 1 50); do test -S grafito-lab && break; sleep .1; done
test -S grafito-lab || { cat server.log; exit 1; }
grep -E '^(Pss|Rss):' /proc/$server/smaps_rollup | sed 's/^/IDLE /'
python -B /tmp/grafito-probe.py 33ccff cyan.ok > cyan.log 2>&1 &
a=$!
python -B /tmp/grafito-probe.py c77dff violet.ok > violet.log 2>&1 &
b=$!
for i in $(seq 1 80); do test -f cyan.ok && test -f violet.ok && break; sleep .1; done
cat cyan.log violet.log server.log
test -f cyan.ok && test -f violet.ok
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
grep -E '^(Pss|Rss):' /proc/$server/smaps_rollup | sed 's/^/ACTIVE /'
python -c 'import pathlib,base64,zlib; x=pathlib.Path("frame.ppm").read_bytes(); p=x.split(b"\\n",3)[3]; colors=[bytes.fromhex("33ccff"),bytes.fromhex("c77dff")]; counts=[sum(p[i:i+3]==c for i in range(0,len(p),3)) for c in colors]; print("PIXELS",counts); assert all(c>=30000 for c in counts); print("CAPTURE:"+base64.b64encode(zlib.compress(x,9)).decode())'
wait "$a"; wait "$b"
wait "$server"
cat server.log
test "$(grep -c GRAFITO_MAP server.log)" -eq 2
test "$(grep -c GRAFITO_UNMAP server.log)" -eq 2
grep GRAFITO_DONE server.log
grep -E 'GRAFITO_RENDER_STATS .*captures=1 buffers=1' server.log
echo GRAFITO-WAYLAND-OK
"""
    if args.xwayland:
        command("ultra-entrar /usr/bin/bash -c 'command -v Xwayland; install -d -m 1777 /tmp/.X11-unix'")
        guest="""set -eu
cd /tmp/grafito-test
export XDG_RUNTIME_DIR=$PWD
export GRAFITO_XWAYLAND_LAB=1
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 22 --capture-on-request --shell-status --xwayland > server.log 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for i in $(seq 1 100); do grep -q 'GRAFITO_X11_READY DISPLAY=' server.log && break; sleep .1; done
grep 'GRAFITO_X11_READY DISPLAY=' server.log || { cat server.log; exit 1; }
display=$(sed -n 's/^GRAFITO_X11_READY DISPLAY=//p' server.log | head -1)
python -B /tmp/grafito-xauth-probe.py "$display"
export XAUTHORITY="$PWD/grafito-xauth/Xauthority"
DISPLAY="$display" python -B /tmp/grafito-x11-probe.py > x11.log 2>&1 &
a=$!
for i in $(seq 1 60); do test -f x11.ok && break; sleep .1; done
test -f x11.ok || { cat x11.log server.log; exit 1; }
grep -E '^(Pss|Rss):' /proc/$server/smaps_rollup | sed 's/^/X11_COMPOSITOR /'
python -B /tmp/grafito-probe.py 33ccff cyan.ok > cyan.log 2>&1 &
b=$!
for i in $(seq 1 40); do test -f cyan.ok && grep -q 'GRAFITO_X11_ASSOCIATED' server.log && break; sleep .05; done
test -f cyan.ok || { cat cyan.log server.log; exit 1; }
python -c 'import json; s=json.load(open("grafito-status.json")); assert s["windows"]==2 and s["visible"]==2,s; print("X11_MIXED_STATUS",s)'
python -c 'import pathlib,sys; exec("for x in pathlib.Path(\\"/proc\\").iterdir():\\n if not x.name.isdecimal(): continue\\n try:\\n  if (x/\\"comm\\").read_text().strip()!=\\"Xwayland\\": continue\\n  st=(x/\\"status\\").read_text(); pp=next(y.split()[1] for y in st.splitlines() if y.startswith(\\"PPid:\\"));\\n  if pp==sys.argv[1]: print(\\"XWAYLAND_PROCESS\\",x.name,next(y for y in (x/\\"smaps_rollup\\").read_text().splitlines() if y.startswith(\\"Pss:\\")))\\n except (OSError,StopIteration): continue")' "$server"
grep -E '^(Pss|Rss):' /proc/$a/smaps_rollup | sed 's/^/X11_CLIENT /'
grep -E '^(Pss|Rss):' /proc/$b/smaps_rollup | sed 's/^/WAYLAND_CLIENT /'
python -c 'import socket,json,time; s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); s.connect("grafito-control.sock"); s.send(b"workspace:2"); time.sleep(.12); a=json.load(open("grafito-status.json")); assert a["workspace"]==2 and a["windows"]==2 and a["visible"]==0,a; s.send(b"workspace:1"); time.sleep(.12); b=json.load(open("grafito-status.json")); assert b["workspace"]==1 and b["visible"]==2,b; print("X11_WORKSPACE_ROUNDTRIP",a,b)'
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
python -c 'import pathlib,base64,zlib; x=pathlib.Path("frame.ppm").read_bytes(); p=x.split(b"\\n",3)[3]; colors=[bytes.fromhex("33ccff"),bytes.fromhex("40d080")]; counts=[sum(p[i:i+3]==c for i in range(0,len(p),3)) for c in colors]; print("MIXED_PIXELS",counts); assert counts[0]>=30000 and counts[1]>=100000; print("CAPTURE:"+base64.b64encode(zlib.compress(x,9)).decode())'
touch x11.close
wait "$a"
for i in $(seq 1 30); do grep -q 'GRAFITO_X11_UNMAP' server.log && break; sleep .05; done
grep 'GRAFITO_X11_UNMAP' server.log
python -c 'import json; s=json.load(open("grafito-status.json")); assert s["windows"]==1 and s["visible"]==1,s; print("X11_REMOVAL_NATIVE_SURVIVES",s)'
wait "$b"
wait "$server"
cat x11.log cyan.log server.log
grep -q X11_EXPOSE_OK x11.log
grep -q GRAFITO_X11_MAP server.log
grep -q GRAFITO_X11_ASSOCIATED server.log
grep -q GRAFITO_UNMAP server.log
grep -q GRAFITO_DONE server.log
test ! -e grafito-xauth && test ! -e /tmp/.X11-unix/X90 && test ! -e /tmp/.X90-lock
echo GRAFITO_XAUTH_CLEANUP_OK
echo GRAFITO-XWAYLAND-OK
echo GRAFITO-WAYLAND-OK
"""
    if args.x11_crash:
        guest=guest.replace('touch x11.close\nwait "$a"', 'python -B /tmp/grafito-x11-crash-probe.py "$server"\nwait "$a" || true\nfor i in $(seq 1 40); do grep -q GRAFITO_X11_CLEANED_NATIVE_STILL_RUNNING server.log && break; sleep .05; done\ngrep GRAFITO_X11_CLEANED_NATIVE_STILL_RUNNING server.log\ntest ! -e grafito-xauth && test ! -e /tmp/.X11-unix/X90 && test ! -e /tmp/.X90-lock\necho XAUTH_CRASH_CREDENTIAL_AND_SOCKET_GONE')
        guest=guest.replace('wait "$b"\nwait "$server"', 'wait "$b"\npython -B /tmp/grafito-probe.py c77dff recovered.ok > recovered.log 2>&1 &\nrecovered=$!\nfor i in $(seq 1 40); do test -f recovered.ok && break; sleep .05; done\ntest -f recovered.ok || { cat recovered.log server.log; exit 1; }\necho XAUTH_NEW_WAYLAND_CLIENT_AFTER_CRASH_OK\nwait "$recovered"\nwait "$server"')
        guest=guest.replace('echo GRAFITO-XWAYLAND-OK','echo GRAFITO-X11-CRASH-OK\necho GRAFITO-XWAYLAND-OK')
    if args.x11_input:
        guest="""set -eu
cd /tmp/grafito-test
export XDG_RUNTIME_DIR=$PWD
export GRAFITO_XWAYLAND_LAB=1
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 22 --capture-on-request --shell-status --xwayland --x11-input-probe > server.log 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for i in $(seq 1 100); do grep -q 'GRAFITO_X11_READY DISPLAY=' server.log && break; sleep .1; done
grep 'GRAFITO_X11_READY DISPLAY=' server.log || { cat server.log; exit 1; }
display=$(sed -n 's/^GRAFITO_X11_READY DISPLAY=//p' server.log | head -1)
python -B /tmp/grafito-xauth-probe.py "$display"
export XAUTHORITY="$PWD/grafito-xauth/Xauthority"
DISPLAY="$display" python -B /tmp/grafito-x11-input-probe.py > x11.log 2>&1 &
a=$!
for i in $(seq 1 100); do grep -q GRAFITO_X11_CLOSE_REFUSED_SAFELY server.log && break; sleep .1; done
grep GRAFITO_X11_CLOSE_REFUSED_SAFELY server.log || { cat x11.log server.log; exit 1; }
test -f x11-input.ok
kill -0 "$a"
python -c 'import json; s=json.load(open("grafito-status.json")); assert s["windows"]==1 and s["visible"]==1,s; print("X11_REFUSED_CLOSE_SURVIVES",s)'
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
python -c 'import pathlib,base64,zlib; x=pathlib.Path("frame.ppm").read_bytes(); p=x.split(b"\\n",3)[3]; n=sum(p[i:i+3]==bytes.fromhex("40d080") for i in range(0,len(p),3)); print("X11_INPUT_PIXELS",n); assert n>=100000; print("CAPTURE:"+base64.b64encode(zlib.compress(x,9)).decode())'
touch x11-arm
for i in $(seq 1 80); do test -f x11-delete.ok && break; sleep .1; done
test -f x11-delete.ok || { cat x11.log server.log; exit 1; }
wait "$a"
for i in $(seq 1 40); do grep -q GRAFITO_X11_UNMAP server.log && break; sleep .05; done
grep GRAFITO_X11_UNMAP server.log
python -c 'import json; s=json.load(open("grafito-status.json")); assert s["windows"]==0 and s["visible"]==0,s; print("X11_CLOSED_BY_CLIENT",s)'
wait "$server"
cat x11.log server.log
grep -q X11_INPUT_OK x11.log
grep -q X11_WM_DELETE_OK x11.log
grep -q GRAFITO_X11_INPUT_PROBE_DONE server.log
grep -q GRAFITO_DONE server.log
echo GRAFITO-X11-INPUT-OK
test ! -e grafito-xauth && test ! -e /tmp/.X11-unix/X90 && test ! -e /tmp/.X90-lock
echo GRAFITO_XAUTH_CLEANUP_OK
echo GRAFITO-XWAYLAND-OK
echo GRAFITO-WAYLAND-OK
"""
    if args.gtk:
        guest="""set -eu
cd /tmp/grafito-test
export XDG_RUNTIME_DIR=$PWD
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 18 --probe-input --capture-on-request > server.log 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for i in $(seq 1 50); do test -S grafito-lab && break; sleep .1; done
test -S grafito-lab || { cat server.log; exit 1; }
grep -E '^(Pss|Rss):' /proc/$server/smaps_rollup | sed 's/^/IDLE /'
GDK_BACKEND=wayland WAYLAND_DISPLAY=grafito-lab python -B /tmp/grafito-gtk-probe.py > gtk.log 2>&1 &
client=$!
for i in $(seq 1 80); do test -f gtk-input.ok && break; sleep .1; done
cat gtk.log server.log
test -f gtk-input.ok
sleep .8
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
grep -E '^(Pss|Rss):' /proc/$server/smaps_rollup | sed 's/^/ACTIVE /'
grep -E '^(Pss|Rss):' /proc/$client/smaps_rollup | sed 's/^/GTK /'
python -c 'import pathlib,base64,zlib; x=pathlib.Path("frame.ppm").read_bytes(); p=x.split(b"\\n",3)[3]; colors=[bytes.fromhex("111419"),bytes.fromhex("38d3ec")]; counts=[sum(p[i:i+3]==c for i in range(0,len(p),3)) for c in colors]; print("GTK_PIXELS",counts); assert counts[0]>=10000 and counts[1]>=30; print("CAPTURE:"+base64.b64encode(zlib.compress(x,9)).decode())'
wait "$client"
wait "$server"
cat server.log gtk.log
grep 'GRAFITO_INPUT_SENT' server.log
grep 'GRAFITO_UNMAP' server.log
grep 'GTK_POINTER_OK' gtk.log
grep 'GTK_KEY_OK' gtk.log
grep 'GRAFITO_DONE' server.log
echo GRAFITO-GTK-OK
"""
    if args.windows or args.desktop:
        guest=guest.replace("--capture-on-request","--capture-on-request --window-probe").replace("touch frame.request","for i in $(seq 1 60); do grep -q GRAFITO_WINDOW_PROBE_DONE server.log && break; sleep .05; done\ngrep -q GRAFITO_WINDOW_PROBE_DONE server.log\ntouch frame.request",1)
        guest=guest.replace("echo GRAFITO-WAYLAND-OK","grep -q 'active=1 visible=1' server.log\ngrep -q 'active=2 visible=1 fullscreen=true' server.log\ngrep -q 'active=2 visible=0' server.log\ngrep -q 'active=1 visible=2' server.log\ngrep -q GRAFITO_CLOSE_REQUEST server.log\necho GRAFITO-WINDOWS-OK\necho GRAFITO-WAYLAND-OK")
        if audio:
            setup="""export HOME=$PWD/home XDG_CONFIG_HOME=$PWD/config XDG_STATE_HOME=$PWD/state XDG_CACHE_HOME=$PWD/cache
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME"
pipewire > pipewire.log 2>&1 & pw=$!
pipewire-pulse > pulse.log 2>&1 & pulse=$!
wireplumber > wireplumber.log 2>&1 & wp=$!
cleanup(){ for pid in "${server:-}" "$wp" "$pulse" "$pw"; do test -z "$pid" || kill "$pid" 2>/dev/null || true; done; }
trap cleanup EXIT
for i in $(seq 1 70); do pactl info >/dev/null 2>&1 && break; sleep .1; done
pactl load-module module-null-sink sink_name=grafito_test
sink=""
for i in $(seq 1 70); do sink=$(wpctl status -n 2>/dev/null | python -c 'import re,sys; m=re.search(r"(\\d+)\\.\\s+grafito_test\\b",sys.stdin.read()); print(m.group(1) if m else "")'); test -n "$sink" && break; sleep .1; done
test -n "$sink" || { wpctl status -n; cat wireplumber.log; exit 1; }
export GRAFITO_TEST_SINK_ID="$sink"
wpctl inspect "$sink" | grep -F 'node.name = "grafito_test"'
wpctl get-volume "$sink"
wpctl set-mute "$sink" 0
/usr/local/bin/grafito-audio --test-sink "$sink" normal | grep -F 'volume=100 muted=false'
/usr/local/bin/grafito-audio --test-sink "$sink" boost 500 | grep -F 'volume=500 muted=false'
/usr/local/bin/grafito-audio --test-sink "$sink" lower | grep -F 'volume=495 muted=false'
/usr/local/bin/grafito-audio --test-sink "$sink" mute | grep -F 'volume=495 muted=true'
/usr/local/bin/grafito-audio --test-sink "$sink" boost 150 | grep -F 'volume=150 muted=true'
/usr/local/bin/grafito-audio --test-sink "$sink" raise | grep -F 'volume=150 muted=true'
if /usr/local/bin/grafito-audio --test-sink "$sink" boost 501; then exit 1; fi
/usr/local/bin/grafito-audio --test-sink "$sink" mute | grep -F 'volume=150 muted=false'
/usr/local/bin/grafito-audio --test-sink "$sink" normal | grep -F 'volume=100 muted=false'
echo GRAFITO-AUDIO-VIRTUAL-OK
"""
            guest=guest.replace("export XDG_RUNTIME_DIR=$PWD","export XDG_RUNTIME_DIR=$PWD\n"+setup,1).replace("--window-probe","--window-probe --audio-control").replace("trap 'kill \"$server\" 2>/dev/null || true' EXIT","",1)
            guest=guest.replace("echo GRAFITO-WINDOWS-OK","grep -F 'GRAFITO_AUDIO_OK raise volume=105 muted=false' server.log\ngrep -F 'GRAFITO_AUDIO_OK lower volume=100 muted=false' server.log\ngrep -F 'GRAFITO_AUDIO_OK mute volume=100 muted=true' server.log\n/usr/local/bin/grafito-audio --test-sink \"$sink\" status | grep -F 'volume=100 muted=true'\necho GRAFITO-AUDIO-SHORTCUTS-OK\necho GRAFITO-WINDOWS-OK")
    if args.desktop:
        # The desktop regression only needs a verified 100% virtual starting state.
        setup=setup.split('/usr/local/bin/grafito-audio --test-sink "$sink" boost 500',1)[0]
        guest="""set -eu
cd /tmp/grafito-test
export XDG_RUNTIME_DIR=$PWD
""" +setup+"""
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 22 --capture-on-request --shell-status > server.log 2>&1 &
server=$!
for i in $(seq 1 60); do test -S grafito-lab && test -S grafito-control.sock && break; sleep .1; done
test -S grafito-control.sock || { cat server.log; exit 1; }
export GDK_BACKEND=wayland WAYLAND_DISPLAY=grafito-lab
python -B /tmp/grafito-desktop-lab.py shell --demo > shell.log 2>&1 &
shellpid=$!
for i in $(seq 1 50); do grep -q 'GRAFITO_LAYER_MAP namespace=grafito-dock' server.log && break; sleep .1; done
grep -q 'GRAFITO_LAYER_MAP namespace=grafito-topbar' server.log || { cat shell.log server.log; exit 1; }
grep -q 'GRAFITO_LAYER_MAP namespace=grafito-dock' server.log || { cat shell.log server.log; exit 1; }
python -B /tmp/grafito-desktop-lab.py cabina > cabina.log 2>&1 &
cab=$!
sleep .15
python -B /tmp/grafito-desktop-lab.py audio --demo > audio.log 2>&1 &
panel=$!
for i in $(seq 1 90); do test -f desktop-shell.ok && test -f desktop-cabina.ok && test -f desktop-audio.ok && break; sleep .1; done
cat shell.log cabina.log audio.log server.log
test -f desktop-shell.ok && test -f desktop-cabina.ok && test -f desktop-audio.ok
cat desktop-shell.ok desktop-cabina.ok desktop-audio.ok
sleep .6
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
cat grafito-status.json
before=$(grep -c '^GRAFITO_DRAW' server.log); sleep 2; after=$(grep -c '^GRAFITO_DRAW' server.log); echo "GRAFITO_DESKTOP_IDLE_DRAWS count=$((after-before)) seconds=2"
grep -E '^(Pss|Rss):' /proc/$server/smaps_rollup | sed 's/^/COMPOSITOR /'
for pid in "$shellpid" "$cab" "$panel"; do grep -E '^(Pss|Rss):' /proc/$pid/smaps_rollup | sed "s/^/CLIENT $pid /"; done
python -c 'import pathlib,base64,zlib; x=pathlib.Path("frame.ppm").read_bytes(); p=x.split(b"\\n",3)[3]; colors=[bytes.fromhex("0c1015"),bytes.fromhex("1c222b"),bytes.fromhex("39d1e5")]; counts=[sum(p[i:i+3]==c for i in range(0,len(p),3)) for c in colors]; print("DESKTOP_PIXELS",counts); assert counts[0]>=5000 and counts[1]>=10000 and counts[2]>=30; print("CAPTURE:"+base64.b64encode(zlib.compress(x,9)).decode())'
/usr/local/bin/grafito-audio --test-sink "$sink" status | grep -F 'volume=125 muted=false'
wait "$cab"; wait "$panel"; wait "$shellpid"; wait "$server"
grep 'GRAFITO_SHELL_SWITCH 2' server.log
grep 'GRAFITO_SHELL_SWITCH 1' server.log
grep -E 'GRAFITO_RENDER_STATS .*captures=1 buffers=1' server.log
grep 'GRAFITO_LAYER_UNMAP' server.log
echo GRAFITO-DESKTOP-OK
echo GRAFITO-WAYLAND-OK
"""
    if args.vulkan:
        guest="""set -eu
cd /tmp/grafito-test
export XDG_RUNTIME_DIR=$PWD WAYLAND_DISPLAY=grafito-lab
echo 'GRAFITO_WSI_ICDS'; ls -l /usr/share/vulkan/icd.d || true
icd=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name 'lvp_icd*.json' -print -quit)
if [ -z "$icd" ] && [ -f /tmp/grafito-swrast.pkg.tar.zst ]; then
    mkdir -p "$PWD/lvp"
    bsdtar -xf /tmp/grafito-swrast.pkg.tar.zst -C "$PWD/lvp"
    test -f "$PWD/lvp/usr/lib/libvulkan_lvp.so"
    export LD_LIBRARY_PATH="$PWD/lvp/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    icd="$PWD/lvp.json"
    python -c 'import json,pathlib; p=pathlib.Path("lvp/usr/lib/libvulkan_lvp.so").resolve(); pathlib.Path("lvp.json").write_text(json.dumps({"file_format_version":"1.0.0","ICD":{"library_path":str(p),"api_version":"1.3.0"}}))'
    ldd "$PWD/lvp/usr/lib/libvulkan_lvp.so"
fi
test -n "$icd" && test -f "$icd" || { echo GRAFITO_WSI_NO_LAVAPIPE; exit 2; }
export VK_DRIVER_FILES="$icd"
ldd /tmp/grafito-vulkan
/tmp/grafito-wayland-lab "$PWD/frame.ppm" 23 --capture-on-request > server.log 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for i in $(seq 1 60); do test -S grafito-lab && break; sleep .1; done
test -S grafito-lab || { cat server.log; exit 1; }
/tmp/grafito-vulkan --shell-prisma --present-frames=3 --present-hold-ms=5000 --clock=20:12 > vulkan.log 2>&1 &
client=$!
for i in $(seq 1 160); do grep -q 'GRAFITO_WSI_FRAME id=2 callback=true' vulkan.log && break; kill -0 "$client" 2>/dev/null || break; sleep .08; done
cat vulkan.log server.log
grep -q 'GRAFITO_WSI_FRAME id=2 callback=true' vulkan.log || exit 1
touch frame.request
for i in $(seq 1 40); do test -f frame.ppm && break; sleep .05; done
test -f frame.ppm
python -c 'import pathlib,base64,zlib; x=pathlib.Path("frame.ppm").read_bytes(); p=x.split(b"\\n",3)[3]; n=sum(p[i:i+3]==bytes.fromhex("e3e7ee") for i in range(0,len(p),3)); print("GRAFITO_WSI_NUMERAL_PIXELS",n); assert n>100; print("CAPTURE:"+base64.b64encode(zlib.compress(x,9)).decode())'
wait "$client"
cat vulkan.log
grep 'GRAFITO_WSI_PRESENT_PASS frames=3.*cpu_readback=0' vulkan.log
test ! -e grafito-desktop.ppm
wait "$server"
cat server.log
echo GRAFITO-VULKAN-WSI-OK
echo GRAFITO-WAYLAND-OK
"""
    if args.latency:
        guest=guest.replace("--probe-input --capture-on-request","--probe-input --capture-on-request --latency-probe").replace("GDK_BACKEND=wayland WAYLAND_DISPLAY=grafito-lab python","GRAFITO_LATENCY=1 GDK_BACKEND=wayland WAYLAND_DISPLAY=grafito-lab python")
    guest=guest.replace("export XDG_RUNTIME_DIR=$PWD", "export XDG_RUNTIME_DIR=$PWD\nexport GRAFITO_LAB_RENDERER="+("egl" if args.egl else "pixman"))
    if args.egl:
        guest=guest.replace(" --capture-on-request", " --capture-on-request --egl")
        guest=guest.replace("export XDG_RUNTIME_DIR=$PWD", "export XDG_RUNTIME_DIR=$PWD\nexport MESA_SHADER_CACHE_DISABLE=true")
        guest=guest.replace("echo GRAFITO-WAYLAND-OK","grep -F 'GRAFITO_BACKEND egl renderer=' server.log\necho GRAFITO-WAYLAND-OK")
    out=command('ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups '+('/usr/bin/dbus-run-session -- ' if audio else '')+'/usr/bin/bash -c '+shlex.quote(guest),90 if audio else 65)
    match=re.search(r'CAPTURE:([A-Za-z0-9+/=]+)',out)
    if not match or ('GRAFITO-GTK-OK' if args.gtk else 'GRAFITO-X11-INPUT-OK' if args.x11_input else 'GRAFITO-X11-CRASH-OK' if args.x11_crash else 'GRAFITO-XWAYLAND-OK' if args.xwayland else 'GRAFITO-WAYLAND-OK') not in out:raise RuntimeError(out[-3000:])
    ppm=zlib.decompress(base64.b64decode(match[1]))
    png(directory/'grafito-wayland-frame.png',ppm)
    report=metal_report+out.replace(match[0],'CAPTURE:(saved PNG)')
    if args.latency:
        # Timestamps use CLOCK_MONOTONIC in the same isolated guest, not host wall clock.
        recv={int(i):int(t) for i,t in re.findall(r'GTK_LATENCY_RECV seq=(\d+) ns=(\d+)',out)}
        paint={int(i):int(t) for i,t in re.findall(r'GTK_LATENCY_PAINT seq=(\d+) ns=(\d+)',out)}
        render={int(i):(int(a),int(b),int(c)) for i,a,b,c in re.findall(r'GRAFITO_LATENCY seq=(\d+) inject_ns=(\d+) render_ns=(\d+) commits=(\d+)',out)}
        expected=set(range(1,25))
        if set(recv)!=expected or set(paint)!=expected or set(render)!=expected:
            raise RuntimeError(f'Incomplete correlated samples: recv={len(recv)} paint={len(paint)} render={len(render)}')
        samples=[]
        for i in range(1,25):
            start,end,commits=render[i]
            if not start<=recv[i]<=paint[i]<=end or commits<1:
                raise RuntimeError(f'Invalid sample ordering seq={i}: {start},{recv[i]},{paint[i]},{end}')
            samples.append(dict(seq=i,inject_ns=start,receive_ns=recv[i],paint_ns=paint[i],render_ns=end,
                input_to_client_ms=(recv[i]-start)/1e6,client_to_paint_ms=(paint[i]-recv[i])/1e6,
                paint_to_render_ms=(end-paint[i])/1e6,input_to_render_ms=(end-start)/1e6))
        def summarize(field):
            v=sorted(x[field] for x in samples)
            return dict(min=v[0],median=statistics.median(v),p95=v[math.ceil(len(v)*.95)-1],p99=v[math.ceil(len(v)*.99)-1],max=v[-1])
        metrics=dict(schema=1,scope='QEMU synthetic key injection to GTK traced paint and completed '+('EGL' if args.egl else 'Pixman')+' render; excludes physical input/display',
            count=len(samples),summary={field:summarize(field) for field in ('input_to_client_ms','client_to_paint_ms','paint_to_render_ms','input_to_render_ms')},samples=samples)
        (directory/'latency.json').write_text(json.dumps(metrics,indent=2),encoding='utf-8')
        print('GRAFITO_LATENCY_VALID',json.dumps(metrics['summary']),flush=True)
    (directory/'report.txt').write_text(report,encoding='utf-8')
    print(report,flush=True)
    print('CAPTURE',directory/'grafito-wayland-frame.png',flush=True)
finally:
    if c:c.close()
    if q.poll() is None:q.terminate()
    try:q.wait(timeout=15)
    except subprocess.TimeoutExpired:q.kill();q.wait()
    serial.close();log.close()
