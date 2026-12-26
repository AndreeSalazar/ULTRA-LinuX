#!/usr/bin/env python3
"""Offline make/zlib bootstrap; physical disks and GPU never attached."""
import base64, hashlib, pathlib, re, socket, subprocess, tarfile, time
ROOT=pathlib.Path(__file__).resolve().parents[1]
B=ROOT/"build"
SOURCE=B/"ultra-pkg-004/upstream/make-4.4.1.tar.gz"
ZLIB=B/"ultra-pkg-004/upstream/zlib-1.4.tar.gz"
BZIP=B/"ultra-pkg-003/upstream/bzip2-1.0.8.tar.gz"
BZIP_RECIPE=ROOT/"src/paquetes-rust/recipes/bzip2-1.0.8-u2.sh"
assert hashlib.sha256(BZIP.read_bytes()).hexdigest()=="ab5a03176ee106d3f0fa90e381da478ddae405918153cca248e682cd0c4a2269"
RECIPE=ROOT/"src/paquetes-rust/recipes/bootstrap-make-zlib.sh"
DISK=B/"grafito-kms-qemu-20261225-220108/prueba-gpt.img"
KERNEL=B/"grafito-menu-039/ULTRA-PC.EFI"
assert hashlib.sha256(SOURCE.read_bytes()).hexdigest()=="dd16fb1d67bfab79a72f5e8390735c49e3e8e70b4945a15ab1f81ddb78658fb3"
assert hashlib.sha256(ZLIB.read_bytes()).hexdigest()=="02dd159783677a749c04adbdd02b55b8a2bcc7e054f51b76b549199a916ad584"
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
OUT=B/("ultra-pkg-family-"+time.strftime("%Y%m%d-%H%M%S"));OUT.mkdir()
with tarfile.open(OUT/"input.tar","x") as tar:
    for path,name in [(SOURCE,"make-4.4.1.tar.gz"),(ZLIB,"zlib-1.4.tar.gz"),(BZIP,"bzip2-1.0.8.tar.gz"),(BZIP_RECIPE,"bzip2-u2.sh"),(RECIPE,"recipe.sh")]:
        info=tar.gettarinfo(str(path),name);assert info.isreg();info.mode=0o644;info.uid=info.gid=0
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
        cmd("ultra-entrar /usr/bin/bash -c 'set -e; install -d -o 1000 -g 1000 /tmp/ultra-family; tar -xf /dev/vdb -C /tmp/ultra-family; chown 1000:1000 /tmp/ultra-family/*'")
        cmd("ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs --bounding-set=-all --inh-caps=-all --ambient-caps=-all /usr/bin/bash /tmp/ultra-family/recipe.sh",540)
        report=(OUT/"report.txt").read_text(errors="replace")
        assert "ULTRA_MAKE_BOOTSTRAP_PASS" in report and "ULTRA_ZLIB_REPRO_PASS" in report and "ULTRA_BZIP2_U2_COVERAGE_PASS" in report
        for name in ("make","zlib-first","bzip2"):
            c.sendall((f"ultra-entrar /usr/bin/bash -c 'set -eo pipefail; printf \"\\nPAYLOAD_BEGIN\\n\"; gzip -n -c /tmp/ultra-family/{name}-payload.tar | base64 -w76; printf \"\\nPAYLOAD_END\\n\"'\n").encode())
            receive(b"\\r?\\nPAYLOAD_BEGIN\\r?\\n")
            b64,_=receive(b"\\r?\\nPAYLOAD_END\\r?\\n",180)
            import gzip,io
            with gzip.GzipFile(fileobj=io.BytesIO(base64.b64decode(b"".join(b64.split()),validate=True))) as f:payload=f.read(16*1024*1024+1)
            if len(payload)>16*1024*1024:raise RuntimeError("payload limit")
            digest=hashlib.sha256(payload).hexdigest()
            if digest not in report:raise RuntimeError("payload SHA mismatch")
            (OUT/f"{name}-payload.tar").write_bytes(payload)
            print("ULTRA_FAMILY_PACKAGE_EXPORTED",OUT,name,digest,len(payload),flush=True)
    finally:
        if c is not None:c.close()
        if q.poll() is None:
            q.terminate()
            try:q.wait(timeout=10)
            except subprocess.TimeoutExpired:q.kill();q.wait()
