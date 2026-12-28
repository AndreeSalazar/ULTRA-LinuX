#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Package exactly two SSD policy files on an isolated copy of the deployed EROFS."""
import hashlib,pathlib,re,socket,subprocess,tarfile,time,shlex,io,json

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=ROOT/'build'
disk=BUILD/'ultra-e-menu-057-20261227-110459/boot-candidate.img'
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
assert disk.is_file()
with kernel.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
out=BUILD/('tubo-cooperacion-'+time.strftime('%Y%m%d-%H%M%S'));out.mkdir()
print(out,flush=True)
image=BUILD/'ultra-tubo-persistencia-20261227-121652/sistema-pc.erofs'
with image.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d'
bundle=out/'fixture.tar'
profile=ROOT/'src/rootfs/bin/ultra-io-perfil'
payload=profile.read_bytes()
payload_sha=hashlib.sha256(payload).hexdigest()
limits=(ROOT/'src/rootfs/bin/ultra-preparar-limites').read_bytes().replace(b'\r\n',b'\n')
limits_sha=hashlib.sha256(limits).hexdigest()
manifest={'usr/local/bin/ultra-io-perfil':payload_sha,'usr/local/libexec/ultra-preparar-limites':limits_sha}
def add_bytes(t,name,data,mode=0o644):
    member=tarfile.TarInfo(name);member.size=len(data);member.uid=member.gid=0;member.mode=mode
    t.addfile(member,io.BytesIO(data))
with tarfile.open(bundle,'x') as t:
    add_bytes(t,'tmp/ultra-io-perfil',payload,0o755)
    add_bytes(t,'tmp/ultra-preparar-limites',limits,0o755)
    add_bytes(t,'tmp/menu-payload-sha256.json',json.dumps(manifest).encode())
    for name,path in [('tmp/compare.py',ROOT/'scripts/probar_e_comparar.py'),('tmp/paquetes.py',BUILD/'gestion-pc/paquetes.py')]:
        add_bytes(t,name,path.read_bytes())
stage=out/'stage.qcow2';raw=out/'output.raw'
subprocess.run(['C:/Program Files/qemu/qemu-img.exe','create','-f','qcow2',str(stage),'12G'],check=True,creationflags=subprocess.CREATE_NO_WINDOW)
with raw.open('xb') as f:f.truncate(4*1024**3)
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu.log').open('wb');serial=(out/'serial.log').open('wb')
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048',
    '-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
    '-drive',f'file={bundle},format=raw,if=virtio,readonly=on','-drive',f'file={image},format=raw,if=virtio,readonly=on','-drive',f'file={stage},format=qcow2,if=virtio','-drive',f'file={raw},format=raw,if=virtio','-display','none','-nic','user,model=virtio-net-pci','-no-reboot',
    '-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS,stdout=qlog,stderr=qlog)
c=None;pending=b'';seq=0
def wait_for(pattern,seconds=120):
    global pending
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        m=re.search(pattern,pending)
        if m:
            result=pending[:m.start()];pending=pending[m.end():]
            return result,m
        if q.poll() is not None:raise RuntimeError('VM exited')
        try:
            data=c.recv(65536)
            if not data:raise RuntimeError('serial EOF')
            serial.write(data);serial.flush();pending+=data
        except socket.timeout:pass
    raise RuntimeError(repr(pending[-600:]))
def cmd(line,seconds=90):
    global seq
    seq+=1;mark=f'PERSIST-{seq}:'
    c.sendall((line+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
    data,match=wait_for((mark+r'(\d+)\r?\n').encode(),seconds)
    output=data.decode(errors='replace')
    print(output,flush=True)
    if int(match[1]):raise RuntimeError('guest test failed')
    return output
try:
    for _ in range(100):
        try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
        except OSError:
            if q.poll() is not None:raise RuntimeError('VM exited')
            time.sleep(.2)
    assert c; c.settimeout(.5);wait_for(b'ultra:~#')
    cmd('stty -echo')
    cmd('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    def arch(line,seconds=90):
        return cmd('ultra-entrar /usr/bin/bash -c '+shlex.quote(line),seconds)
    network='for p in /sys/class/net/*; do iface=${p##*/}; [ "$iface" = lo ] && continue; ip link set "$iface" up; ip addr replace 10.0.2.15/24 dev "$iface"; ip route replace default via 10.0.2.2; break; done; echo nameserver 10.0.2.3 > /etc/resolv.conf'
    arch('if ! command -v mkfs.erofs >/dev/null; then '+network+'; python /tmp/paquetes.py / erofs-utils; fi; command -v fsck.erofs',240)
    result=arch(f"""set -euxo pipefail
test $(blockdev --getsize64 /dev/vdd) -eq 12884901888
test $(blockdev --getsize64 /dev/vde) -eq 4294967296
sha256sum /dev/vdc | grep -F 3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d
mkdir -p /tmp/oldsys /tmp/newsys /tmp/stage
mount -t erofs -o ro /dev/vdc /tmp/oldsys
mkfs.ext4 -F -q /dev/vdd
mount /dev/vdd /tmp/stage
mkdir /tmp/stage/root
cp -a /tmp/oldsys/. /tmp/stage/root/
sha256sum /tmp/oldsys/usr/local/libexec/ultra-preparar-limites | grep -F c3fade808a62ccaeb02be05a95780d6928f5971cf464dd31e5119c0c176434e6
install -m 755 /tmp/ultra-io-perfil /tmp/stage/root/usr/local/bin/ultra-io-perfil
install -m 755 /tmp/ultra-preparar-limites /tmp/stage/root/usr/local/libexec/ultra-preparar-limites
mkfs.erofs --quiet --workers=2 -zlz4hc,level=8 -T 0 /tmp/stage/candidate.erofs /tmp/stage/root
fsck.erofs /tmp/stage/candidate.erofs
mount -t erofs -o ro,loop /tmp/stage/candidate.erofs /tmp/newsys
sha256sum /tmp/newsys/usr/local/bin/ultra-io-perfil | grep -F {payload_sha}
sha256sum /tmp/newsys/usr/local/libexec/ultra-preparar-limites | grep -F {limits_sha}
python -B /tmp/compare.py
n=$(stat -c %s /tmp/stage/candidate.erofs)
test "$n" -lt 4294967296
sum=$(sha256sum /tmp/stage/candidate.erofs | cut -d' ' -f1)
dd if=/tmp/stage/candidate.erofs of=/dev/vde bs=4M conv=fsync status=none
echo "TUBO_FUERTE_IMAGE $n $sum"
""",1200)
    match=re.search(r'TUBO_FUERTE_IMAGE (\d+) ([a-f0-9]{64})',result)
    assert match and 'ULTRA_E_FULL_COMPARE_PASS' in result
    n=int(match[1]);digest=hashlib.sha256()
    candidate=out/'sistema-pc.erofs'
    with raw.open('rb') as source,candidate.open('xb') as target:
        remaining=n
        while remaining:
            data=source.read(min(remaining,4*1024**2));assert data
            digest.update(data);target.write(data);remaining-=len(data)
    assert digest.hexdigest()==match[2]
    (out/'imagen.json').write_text(json.dumps(dict(bytes=n,sha256=match[2],base='3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d',payload=manifest),indent=2))
    print('TUBO_FUERTE_CANDIDATE_VERIFIED',candidate,match[2],flush=True)
finally:
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();serial.close()
