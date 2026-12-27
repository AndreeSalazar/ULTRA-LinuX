#!/usr/bin/env python3
"""Measure exact installed ULTRA image as a read-only secondary drive."""
import hashlib,pathlib,re,socket,subprocess,tarfile,time,shlex

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=ROOT/'build'
disk=BUILD/'ultra-e-menu-057-20261227-110459/boot-candidate.img'
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
assert disk.is_file()
with kernel.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
out=BUILD/('ownership-qemu-'+time.strftime('%Y%m%d-%H%M%S'));out.mkdir()
print(out,flush=True)
image=BUILD/'ultra-tubo-persistencia-20261227-121652/sistema-pc.erofs'
with image.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d'
bundle=out/'fixture.tar'
with tarfile.open(bundle,'x') as t:
    path=ROOT/'scripts/auditar_propiedad_imagen.py'
    t.add(path,arcname='tmp/auditar_propiedad_imagen.py')
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu.log').open('wb');serial=(out/'serial.log').open('wb')
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048',
    '-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
    '-drive',f'file={bundle},format=raw,if=virtio,readonly=on','-drive',f'file={image},format=raw,if=virtio,readonly=on','-display','none','-nic','none','-no-reboot',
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
try:
    for _ in range(100):
        try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
        except OSError:
            if q.poll() is not None:raise RuntimeError('VM exited')
            time.sleep(.2)
    assert c; c.settimeout(.5);wait_for(b'ultra:~#')
    cmd('stty -echo')
    cmd('ultra-entrar /usr/bin/tar -xf /dev/vdb -C /')
    cmd('ultra-entrar /usr/bin/mkdir -p /tmp/ultra-measure')
    cmd('mount -t erofs -o ro /dev/vdc /arch/tmp/ultra-measure')
    cmd('ultra-entrar /usr/bin/python -B /tmp/auditar_propiedad_imagen.py /tmp/ultra-measure',180)
    cmd('umount /arch/tmp/ultra-measure')

finally:
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();serial.close()
