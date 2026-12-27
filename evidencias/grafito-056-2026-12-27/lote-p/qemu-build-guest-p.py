from pathlib import Path
import os,shutil,subprocess,re,lzma,stat,gzip
root=Path('qemu056p/root').resolve(); guest=Path('qemu056p/guest-p').resolve();guest.mkdir(exist_ok=True)
def put(src,rel):
 p=guest/rel;p.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(src,p)
def text(rel,value,mode=0o644):
 p=guest/rel;p.parent.mkdir(parents=True,exist_ok=True);p.write_text(value);p.chmod(mode)
for d in ('bin','usr/bin','usr/sbin','dev','proc','sys','run','tmp','home/ultra','etc','lib/x86_64-linux-gnu','lib64','modules'): (guest/d).mkdir(parents=True,exist_ok=True)
put(root/'usr/bin/busybox','bin/busybox')
(guest/'bin/sh').is_symlink() or (guest/'bin/sh').symlink_to('busybox')
env=dict(os.environ,LD_LIBRARY_PATH=str(root/'usr/lib/x86_64-linux-gnu'))
sources=[(Path('native-tests-p').resolve(),'usr/bin/native-tests'),(Path('wayland-tests-p').resolve(),'usr/bin/wayland-tests'),(Path('/usr/bin/python3').resolve(),'usr/bin/python3'),(Path('target056p/release/grafito-kms-lab').resolve(),'usr/bin/grafito-kms-lab'),(Path('/usr/bin/setpriv'),'usr/bin/setpriv'),(root/'usr/sbin/seatd','usr/sbin/seatd'),(root/'usr/lib/x86_64-linux-gnu/libseat.so.1','lib/x86_64-linux-gnu/libseat.so.1')]
for src,rel in sources:
 put(src,rel)
 for line in subprocess.check_output(['ldd',str(src)],text=True,env=env).splitlines():
  if 'not found' in line:raise RuntimeError(line)
  m=re.search(r'=> (/\S+)',line) or re.match(r'\s*(/\S+)',line)
  if not m:continue
  f=Path(m.group(1));dest='lib64/'+f.name if f.name.startswith('ld-linux') else 'lib/x86_64-linux-gnu/'+f.name
  put(f,dest)
# Native protocol fixture uses only guest-pocal AF_UNIX and memfd.
if not (guest/'usr/lib/python3.13').exists():shutil.copytree('/usr/lib/python3.13',guest/'usr/lib/python3.13',dirs_exist_ok=True,symlinks=True)
if not (guest/'usr/share/X11/xkb').exists():shutil.copytree('/usr/share/X11/xkb',guest/'usr/share/X11/xkb',dirs_exist_ok=True,symlinks=True)
put(Path('base056p/source/wayland-lab/probe.py'),'fixtures/probe.py')
put(Path('base056p/source/wayland-lab/relative_probe.py'),'fixtures/relative_probe.py')
put(Path('qemu056p/uinput-fixture.py'),'fixtures/uinput-fixture.py')
for src in (guest/'usr/lib/python3.13/lib-dynload').glob('*.so'):
 for line in subprocess.check_output(['ldd',str(src)],text=True,env=env).splitlines():
  m=re.search(r'=> (/\S+)',line) or re.match(r'\s*(/\S+)',line)
  if not m:continue
  f=Path(m.group(1));dest='lib64/'+f.name if f.name.startswith('ld-linux') else 'lib/x86_64-linux-gnu/'+f.name
  put(f,dest)
vkroot=Path('rust056p/sysroot').resolve()
for src in [Path('/usr/lib/x86_64-linux-gnu/libvulkan.so.1'),vkroot/'usr/lib/x86_64-linux-gnu/libvulkan_lvp.so']:
 put(src,'lib/x86_64-linux-gnu/'+src.name)
 for line in subprocess.check_output(['ldd',str(src)],text=True,env=dict(os.environ,LD_LIBRARY_PATH=str(vkroot/'usr/lib/x86_64-linux-gnu'))).splitlines():
  if 'not found' in line:raise RuntimeError(line)
  m=re.search(r'=> (/\S+)',line) or re.match(r'\s*(/\S+)',line)
  if not m:continue
  f=Path(m.group(1));dest='lib64/'+f.name if f.name.startswith('ld-linux') else 'lib/x86_64-linux-gnu/'+f.name
  put(f,dest)
put(vkroot/'usr/share/vulkan/icd.d/lvp_icd.json','usr/share/vulkan/icd.d/lvp_icd.json')
version='6.12.117+deb13-amd64'
deps=''.join(subprocess.check_output([str(root/'usr/sbin/modprobe'),'--show-depends','-d',str(root),'-S',version,n],text=True,env=env)+'\n' for n in ('virtio_gpu','evdev','uinput'))
module_names=[]
for line in deps.splitlines():
 if not line.startswith('insmod '):continue
 src=Path(line.split()[1]);name=src.name.removesuffix('.xz');
 if name not in module_names:(guest/'modules'/name).write_bytes(lzma.decompress(src.read_bytes()));module_names.append(name)
text('etc/passwd','root:x:0:0:root:/root:/bin/sh\nultra:x:1000:1000:ultra:/home/ultra:/bin/sh\n')
text('etc/group','root:x:0:\nultra:x:1000:\n')
text('etc/nsswitch.conf','passwd: files\ngroup: files\n')
text('init','''#!/bin/sh
/bin/busybox --install -s /bin
export PATH=/bin:/usr/bin:/usr/sbin
export HOME=/home/ultra
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
mount -t tmpfs tmpfs /run
mkdir -p /run/user/1000
chown 1000:1000 /home/ultra /run/user/1000
chmod 700 /run/user/1000
chmod 1777 /tmp
echo 'GRAFITO_QEMU_TCG_GUEST_START no_disks=true no_network=true'
''' + '\n'.join(f'insmod /modules/{m} || echo "module failed {m}"' for m in module_names)+'''
sleep 1
ls -l /dev/dri
export SEATD_VTBOUND=0
seatd -g ultra &
pid=$!
i=0
while [ ! -S /run/seatd.sock ] && [ "$i" -lt 10 ]; do sleep 1; i=$((i+1)); done
card=""
for f in /dev/dri/card*; do [ -c "$f" ] && card="$f" && break; done
if [ -z "$card" ]; then echo 'GRAFITO_QEMU_NO_CARD'; poweroff -f; fi
run_test() {
  /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock /usr/bin/grafito-kms-lab "$1" "$card"
}
run_test --seat-vm-flip
blocking=$?
echo GRAFITO_QEMU_BLOCKING_STATUS=$blocking
run_test --seat-vm-flip-event
event=$?
echo GRAFITO_QEMU_EVENT_STATUS=$event
run_test --seat-vm-mailbox
mailbox=$?
echo GRAFITO_QEMU_MAILBOX_STATUS=$mailbox
run_test --seat-vm-dma-fence
dma=$?
echo GRAFITO_QEMU_DMA_FENCE_STATUS=$dma
/usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 GRAFITO_TEST_CLIENT_DIR=/fixtures XKB_CONFIG_ROOT=/usr/share/X11/xkb /usr/bin/wayland-tests --ignored --exact native::frame_lease_tests::real_buffer_lease_and_callback_generation --nocapture
lease=$?
echo GRAFITO_QEMU_LEASE_STATUS=$lease
/usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 GRAFITO_TEST_CLIENT_DIR=/fixtures XKB_CONFIG_ROOT=/usr/share/X11/xkb /usr/bin/wayland-tests --ignored --exact native::frame_lease_tests::real_mailbox_cohorts_discard_and_retry --nocapture
cohort=$?
echo GRAFITO_QEMU_COHORT_STATUS=$cohort
/usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 GRAFITO_TEST_CLIENT_DIR=/fixtures XKB_CONFIG_ROOT=/usr/share/X11/xkb /usr/bin/wayland-tests --ignored --exact native::frame_lease_tests::real_mailbox_supersede_keeps_callback_order --nocapture
supersede=$?
echo GRAFITO_QEMU_SUPERSEDE_STATUS=$supersede
(
 cd /home/ultra
 i=0
 while [ ! -S /run/user/1000/grafito-live ] && [ "$i" -lt 100 ]; do sleep 0.1; i=$((i+1)); done
 /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=grafito-live /usr/bin/python3 /fixtures/probe.py cc2200 integrated.ok integrated
) >/run/integrated-client.log 2>&1 &
client=$!
/usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 XKB_CONFIG_ROOT=/usr/share/X11/xkb LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json LP_NUM_THREADS=2 /usr/bin/grafito-kms-lab --seat-vm-mailbox-integrated "$card"
integrated=$?
touch /home/ultra/integrated-stop
wait "$client"; client_status=$?
cat /run/integrated-client.log
[ -f /home/ultra/integrated.ok ] || client_status=1
echo GRAFITO_QEMU_INTEGRATED_STATUS=$integrated client=$client_status


/usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra XDG_RUNTIME_DIR=/run/user/1000 GRAFITO_TEST_CLIENT_DIR=/fixtures XKB_CONFIG_ROOT=/usr/share/X11/xkb /usr/bin/native-tests --ignored --exact vulkan_bridge::native_relative_pointer_roundtrip --nocapture
relative=$?
echo GRAFITO_QEMU_RELATIVE_STATUS=$relative
/usr/bin/python3 /fixtures/uinput-fixture.py >/run/uinput.log 2>&1 &
ip=$!
i=0
while [ ! -f /run/grafito-test-evdev ] && [ "$i" -lt 8 ]; do sleep 1; i=$((i+1)); done
if [ -f /run/grafito-test-evdev ]; then
 /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all env -i PATH=/usr/bin:/bin HOME=/home/ultra GRAFITO_TEST_EVDEV="$(cat /run/grafito-test-evdev)" /usr/bin/native-tests --ignored --exact native_input::tests::virtual_evdev_kernel_clock_and_records --nocapture
 input=$?
else input=1; fi
wait "$ip"; writer=$?
cat /run/uinput.log
echo GRAFITO_QEMU_EVDEV_STATUS=$input writer=$writer
if [ "$blocking" = 0 ] && [ "$event" = 0 ] && [ "$mailbox" = 0 ] && [ "$dma" = 0 ] && [ "$lease" = 0 ] && [ "$cohort" = 0 ] && [ "$supersede" = 0 ] && [ "$integrated" = 0 ] && [ "$client_status" = 0 ] && [ "$relative" = 0 ] && [ "$input" = 0 ] && [ "$writer" = 0 ]; then echo GRAFITO_QEMU_TEST_PASS; else echo GRAFITO_QEMU_TEST_FAIL; fi
kill "$pid"
sleep 1
poweroff -f
''',0o755)
# newc initramfs; all contents are public packages + the candidate binary.
def record(name,mode,data=b'',major=0,minor=0):
 b=name.encode()+b'\0'
 fields=[0,mode,0,0,1,0,len(data),0,0,major,minor,len(b),0]
 header=b'070701'+b''.join(f'{x:08x}'.encode() for x in fields)
 assert len(header)==110
 result=header+b;result+=b'\0'*((-len(result))%4);result+=data;result+=b'\0'*((-len(result))%4)
 return result
with gzip.open('qemu056p/initrd-p.cpio.gz','wb',compresslevel=5) as f:
 for p in sorted(guest.rglob('*')):
  rel=str(p.relative_to(guest));st=p.lstat()
  if p.is_symlink():f.write(record(rel,stat.S_IFLNK|0o777,os.readlink(p).encode()))
  elif p.is_dir():f.write(record(rel,stat.S_IFDIR|0o755))
  elif p.is_file():f.write(record(rel,stat.S_IFREG|(st.st_mode&0o777),p.read_bytes()))
 f.write(record('dev/console',stat.S_IFCHR|0o600,b'',5,1))
 f.write(record('dev/null',stat.S_IFCHR|0o666,b'',1,3))
 f.write(record('TRAILER!!!',0))
print('initrd ready',Path('qemu056p/initrd-p.cpio.gz').stat().st_size,'modules',module_names)
