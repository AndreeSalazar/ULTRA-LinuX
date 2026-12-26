#!/usr/bin/env python3
"""Offline UPKG family composition test; physical disks and GPU never attached."""
import base64, hashlib, pathlib, re, socket, subprocess, tarfile, time
ROOT=pathlib.Path(__file__).resolve().parents[1]
B=ROOT/"build"
import json, sys
FAMILY=B/"ultra-pkg-family-final-20261226"
LAB=B/"ultra-pkg-upstream-20261226-043047"
BIN=B/"ultra-pkg-004/x86_64-unknown-linux-musl/release/ultra-pkg"
RECIPE=ROOT/"scripts/probar_compresion_upkg.sh"
assert hashlib.sha256(BIN.read_bytes()).hexdigest()=="8939e4c724d97764c61f4351a1fa2e620447b659e6a91b47983934fc83faa14b"
subprocess.run([sys.executable,str(ROOT/'scripts/verificar_indice_ultra.py'),str(FAMILY/'index.json'),str(FAMILY/'index.sig'),str(LAB/'lab-public.pem'),"d4690944a6cfd34c0f19bdb56c59fa4aec655cbf248036fe931c219c0d59a140","3","--openssl","C:/Program Files/Git/usr/bin/openssl.exe"],check=True,creationflags=subprocess.CREATE_NO_WINDOW)
index=json.loads((FAMILY/'index.json').read_text())
assert index['generation']==3 and len(index['packages'])==6
pairs='PAIRS=(\n'+''.join('  '+p['artifact']+' '+p['sha256']+'\n' for p in index['packages'])+')\n'
assert (FAMILY/'verified-pairs.sh').read_text()==pairs
FILES=[FAMILY/p['artifact'] for p in index['packages']]
PAIRS=FAMILY/'verified-pairs.sh'
DISK=B/"grafito-kms-qemu-20261225-220108/prueba-gpt.img"
KERNEL=B/"grafito-menu-039/ULTRA-PC.EFI"
assert hashlib.sha256(KERNEL.read_bytes()).hexdigest()=="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
with DISK.open("rb") as f:
    f.seek(512)
    assert f.read(8)==b"EFI PART"
    f.seek(2048*512)
    h=hashlib.sha256()
    remaining=2923032576
    while remaining:
        chunk=f.read(min(4*1024*1024,remaining))
        if not chunk:raise RuntimeError("truncated EROFS")
        h.update(chunk);remaining-=len(chunk)
    assert h.hexdigest()=="140bce5c629cc208109a703fe49329e7d4fd2452a76fb5b94fb223f6ec1332bf"
OUT=B/("ultra-pkg-compression-test-"+time.strftime("%Y%m%d-%H%M%S"));OUT.mkdir()
with tarfile.open(OUT/"input.tar","x") as tar:
    for path,name in [(RECIPE,"test.sh"),(BIN,"ultra-pkg"),(PAIRS,"verified-pairs.sh"),*((p,p.name) for p in FILES)]:
        info=tar.gettarinfo(str(path),name);assert info.isreg();info.mode=0o755 if name=="ultra-pkg" else 0o644;info.uid=info.gid=0
        with path.open("rb") as f:tar.addfile(info,f)
with socket.socket() as s:
    s.bind(("127.0.0.1",0));port=s.getsockname()[1]
with (OUT/"qemu.log").open("wb") as log:
    q=subprocess.Popen(["C:/Program Files/qemu/qemu-system-x86_64.exe","-machine","pc",
        "-accel","whpx","-cpu","host","-smp","2","-m","2048","-kernel",str(KERNEL),
        "-drive",f"file={DISK},format=raw,if=virtio,snapshot=on",
        "-drive",f"file={OUT/'input.tar'},format=raw,if=virtio,readonly=on",
        "-nic","none","-display","none","-no-reboot","-monitor","none",
        "-serial",f"tcp:127.0.0.1:{port},server=on,wait=on"],stdout=log,stderr=log,
        creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    c=None;pending=b"";seq=0
    try:
        for _ in range(100):
            try:c=socket.create_connection(("127.0.0.1",port),timeout=1);break
            except OSError:
                if q.poll() is not None:raise RuntimeError("VM exited")
                time.sleep(.2)
        if c is None:raise RuntimeError("no serial")
        c.settimeout(.5)
        def receive(pattern,timeout=120):
            global pending
            end=time.monotonic()+timeout
            while time.monotonic()<end:
                m=re.search(pattern,pending)
                if m:
                    result=pending[:m.start()];pending=pending[m.end():];return result,m
                if len(pending)>8*1024*1024:raise RuntimeError("serial cap")
                if q.poll() is not None:raise RuntimeError("VM exited")
                try:
                    chunk=c.recv(65536)
                    if not chunk:raise RuntimeError("EOF")
                    with (OUT/"serial-live.log").open("ab") as lf:lf.write(chunk)
                    pending+=chunk
                except socket.timeout:pass
            raise RuntimeError("serial timeout "+repr(pending[-1000:]))
        def cmd(line,timeout=120):
            global seq
            seq+=1;mark=f"ULTRA_CMD_{seq}:"
            c.sendall((line+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
            b,m=receive((r"\r?\n"+mark+r"(\d+)\r?\n").encode(),timeout)
            with (OUT/"report.txt").open("ab") as f:f.write(b)
            if int(m[1]):raise RuntimeError(b[-5000:].decode(errors="replace"))
            print(b.decode(errors="replace")[-3500:],flush=True)
        receive(b"ultra:~#")
        cmd("stty -echo")
        cmd("ultra-entrar /usr/bin/bash -c 'set -e; install -d -o 1000 -g 1000 /tmp/ultra-upkg; tar -xf /dev/vdb -C /tmp/ultra-upkg; chown 1000:1000 /tmp/ultra-upkg/*'")
        cmd("ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs --bounding-set=-all --inh-caps=-all --ambient-caps=-all /usr/bin/bash /tmp/ultra-upkg/test.sh",240)
        assert "ULTRA_PKG_COMPLETE_COMPRESSION_FAMILY_PASS" in (OUT/"report.txt").read_text(errors="replace")
    finally:
        if c is not None:c.close()
        if q.poll() is None:
            q.terminate()
            try:q.wait(timeout=10)
            except subprocess.TimeoutExpired:q.kill();q.wait()
