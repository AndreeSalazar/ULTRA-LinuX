#!/usr/bin/env python3
"""Verify composed Bash and Readline UPKG candidates with real PTY, preserving /etc."""
import hashlib,pathlib,re,socket,subprocess,tarfile,time,shlex

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=ROOT/'build'
disk=BUILD/'ultra-e-menu-057-20261227-110459/boot-candidate.img'
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
assert disk.is_file()
with kernel.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
out=BUILD/('terminal-upkg-qemu-'+time.strftime('%Y%m%d-%H%M%S'));out.mkdir()
print(out,flush=True)
repo=BUILD/'ultra-pkg-family-readline-20261227'
binary=BUILD/'ultra-pkg-051/x86_64-unknown-linux-musl/release/ultra-pkg'
public=BUILD/'ultra-pkg-upstream-20261226-043047/lab-public.pem'
catalog=ROOT/'src/paquetes-rust/recipes/catalogo-terminal-candidato.tsv'
snapshot=ROOT/'evidencias/ultra-pkg-2026-12-26/inventario.tsv'
bundle=out/'fixture.tar'
with tarfile.open(bundle,'x') as t:
    sources=[(binary,'ultra-pkg'),(public,'public.pem'),(catalog,'catalog.tsv'),(snapshot,'snapshot.tsv'),(ROOT/'src/rootfs/bin/ultra','ultra-wrapper')]
    sources += [(ROOT/'scripts'/n,n) for n in ('planificar_transicion_ultra.py','verificar_indice_ultra.py','probar_transicion_ultra.py','probar_readline_pty.py')]
    sources += [(p,'repository/'+p.name) for p in [repo/'index.json',repo/'index.sig',*sorted(repo.glob('*.upkg'))]]
    for path,name in sources:
        info=t.gettarinfo(str(path),'tmp/ultra-pkg-transicion/'+name)
        info.mode=0o755 if name=='ultra-pkg' else 0o644;info.uid=info.gid=0
        with path.open('rb') as f:t.addfile(info,f)
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu.log').open('wb');serial=(out/'serial.log').open('wb')
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048',
    '-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
    '-drive',f'file={bundle},format=raw,if=virtio,readonly=on','-display','none','-nic','none','-no-reboot',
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
    base='/tmp/ultra-pkg-transicion'
    pin='d4690944a6cfd34c0f19bdb56c59fa4aec655cbf248036fe931c219c0d59a140'
    import hashlib
    cp=hashlib.sha256(catalog.read_bytes()).hexdigest();sp=hashlib.sha256(snapshot.read_bytes()).hexdigest()
    cmd("ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs /usr/bin/bash -c "+shlex.quote(f"set -e; cd {base}; python -B planificar_transicion_ultra.py {base}/ultra-pkg catalog.tsv snapshot.tsv repository/index.json repository/index.sig public.pem {pin} 6 bash --catalog-pin {cp} --snapshot-pin {sp} > /tmp/terminal-plan.json; python -c 'import json; p=json.load(open(\"/tmp/terminal-plan.json\")); assert len(p[\"candidates\"])==2 and len(p[\"borrowed_exact\"])==2'; sha256sum /etc/inputrc /usr/bin/bash /usr/lib/libreadline.so.8 /usr/lib/libhistory.so.8 > /tmp/terminal-original; ./ultra-pkg componer /tmp/ultra-terminal-stage repository/bash-5.3.20-u1-x86_64.upkg 6d58618c7acb93ca40ee1b30e9324372c67e95c44bcd5fad8ea72875fe09f3d5 repository/readline-8.3.6-u1-x86_64.upkg e84864f7d87641c94f74bca51725d25891df16c767ba11aee03f48cbb7348d0a; LD_LIBRARY_PATH=/tmp/ultra-terminal-stage/usr/lib ldd /tmp/ultra-terminal-stage/usr/bin/bash | grep -F /tmp/ultra-terminal-stage/usr/lib/libreadline.so.8; LD_LIBRARY_PATH=/tmp/ultra-terminal-stage/usr/lib python -B probar_readline_pty.py /tmp/ultra-terminal-stage/usr/bin/bash; sha256sum -c /tmp/terminal-original"),120)
    print('ULTRA_TERMINAL_FAMILY_SIGNED_STAGE_LINUX_PASS',flush=True)
finally:
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();serial.close()
