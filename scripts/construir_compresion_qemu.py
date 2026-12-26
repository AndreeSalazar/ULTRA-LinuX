#!/usr/bin/env python3
"""Offline LZ4/XZ/Zstd family; physical disks and GPU never attached."""
import base64, hashlib, pathlib, re, socket, subprocess, tarfile, time
ROOT=pathlib.Path(__file__).resolve().parents[1]
B=ROOT/"build"
FAMILY=B/"ultra-pkg-family-20261226-044315"
UPSTREAM=B/"ultra-pkg-005/upstream"
BIN=B/"ultra-pkg-004/x86_64-unknown-linux-musl/release/ultra-pkg"
RECIPE=ROOT/"src/paquetes-rust/recipes/compresion-familia2.sh"
NORMALIZE=ROOT/"scripts/normalizar_staging_compresion.py"
INPUTS=[(FAMILY/"make-4.4.1-u1-x86_64.upkg","74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d"),(FAMILY/"zlib-1.4-u1-x86_64.upkg","a9df9927c023000707fb0de09fb823fa405d8edf8f16cd8fee35b6ba70d1fbf7"),(UPSTREAM/"lz4-1.10.0.tar.gz","537512904744b35e232912055ccf8ec66d768639ff3abe5788d90d792ec5f48b"),(UPSTREAM/"xz-5.8.5.tar.gz","7393bd41ebac79c9817547f27b599a55db5574978f5902453f5a9e6665fec789"),(UPSTREAM/"zstd-1.5.7.tar.gz","eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3"),(BIN,"8939e4c724d97764c61f4351a1fa2e620447b659e6a91b47983934fc83faa14b")]
for p,h in INPUTS:assert hashlib.sha256(p.read_bytes()).hexdigest()==h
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
OUT=B/("ultra-pkg-compress-"+time.strftime("%Y%m%d-%H%M%S"));OUT.mkdir()
with tarfile.open(OUT/"input.tar","x") as tar:
    for path,name in [(p,p.name) for p,h in INPUTS]+[(RECIPE,"recipe.sh"),(NORMALIZE,"normalize.py")]:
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
        cmd("ultra-entrar /usr/bin/bash -c 'set -e; install -d -o 1000 -g 1000 /tmp/ultra-compress; tar -xf /dev/vdb -C /tmp/ultra-compress; chown 1000:1000 /tmp/ultra-compress/*'")
        cmd("ultra-entrar /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs --bounding-set=-all --inh-caps=-all --ambient-caps=-all /usr/bin/bash /tmp/ultra-compress/recipe.sh",540)
        report=(OUT/"report.txt").read_text(errors="replace")
        assert all(marker in report for marker in ("ULTRA_LZ4_PASS","ULTRA_XZ_PASS","ULTRA_ZSTD_PASS"))
        for name in ("lz4","xz","zstd"):
            c.sendall((f"ultra-entrar /usr/bin/bash -c 'set -eo pipefail; printf \"\\nPAYLOAD_BEGIN\\n\"; gzip -n -c /tmp/ultra-compress/{name}-payload.tar | base64 -w76; printf \"\\nPAYLOAD_END\\n\"'\n").encode())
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
