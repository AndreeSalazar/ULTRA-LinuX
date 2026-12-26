#!/usr/bin/env python3
"""Export only pacman local desc metadata from a verified, disposable ULTRA image."""
import base64
import hashlib
import json
import pathlib
import re
import socket
import struct
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
BUILD = ROOT / "build"
IMAGE = BUILD / "grafito-kms-qemu-20261225-220108/prueba-gpt.img"
KERNEL = BUILD / "grafito-menu-039/ULTRA-PC.EFI"
EXPECTED = "140bce5c629cc208109a703fe49329e7d4fd2452a76fb5b94fb223f6ec1332bf"
SIZE = 2923032576
assert hashlib.sha256(KERNEL.read_bytes()).hexdigest() == "11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
with IMAGE.open("rb") as f:
    f.seek(512)
    assert f.read(8) == b"EFI PART"
    f.seek(1024 + 32)
    start, end = struct.unpack("<QQ", f.read(16))
    assert start == 2048 and (end-start+1)*512 >= SIZE
    f.seek(start*512)
    h = hashlib.sha256()
    remaining = SIZE
    while remaining:
        data = f.read(min(4*1024*1024, remaining))
        if not data:
            raise RuntimeError("truncated image")
        h.update(data)
        remaining -= len(data)
    assert h.hexdigest() == EXPECTED, "EROFS SHA mismatch"
OUT = BUILD / ("ultra-pkg-inventory-" + time.strftime("%Y%m%d-%H%M%S"))
OUT.mkdir()
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
with (OUT/"qemu.log").open("wb") as log:
    q = subprocess.Popen(
        ["C:/Program Files/qemu/qemu-system-x86_64.exe", "-machine", "pc",
         "-accel", "whpx", "-cpu", "host", "-smp", "2", "-m", "2048",
         "-kernel", str(KERNEL), "-drive", f"file={IMAGE},format=raw,if=virtio,snapshot=on",
         "-nic", "none", "-display", "none", "-no-reboot", "-monitor", "none",
         "-serial", f"tcp:127.0.0.1:{port},server=on,wait=on"],
        stdout=log, stderr=log,
        creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    c = None
    pending = b""
    try:
        for _ in range(100):
            try:
                c = socket.create_connection(("127.0.0.1", port), timeout=1)
                break
            except OSError:
                if q.poll() is not None:
                    raise RuntimeError("VM exited")
                time.sleep(.2)
        if c is None:
            raise RuntimeError("no serial connection")
        c.settimeout(.5)
        def receive(pattern, timeout=120):
            global pending
            end = time.monotonic()+timeout
            while time.monotonic()<end:
                m = re.search(pattern, pending)
                if m:
                    result=pending[:m.start()]
                    pending=pending[m.end():]
                    return result
                if len(pending)>8*1024*1024:
                    raise RuntimeError("serial cap exceeded")
                if q.poll() is not None:
                    raise RuntimeError("VM exited")
                try:
                    chunk=c.recv(65536)
                    if not chunk:
                        raise RuntimeError("EOF")
                    pending+=chunk
                except socket.timeout:
                    pass
            raise RuntimeError("serial timeout: "+repr(pending[-400:]))
        receive(b"ultra:~#")
        c.sendall(b"stty -echo; printf '\\nECHO_OK\\n'\n")
        receive(b"\\r?\\nECHO_OK\\r?\\n")
        # Only desc files, no install scripts, user data or package payloads.
        c.sendall(b"ultra-entrar /usr/bin/bash -c 'set -eo pipefail; cd /var/lib/pacman/local; printf \"\\nDB_BEGIN\\n\"; tar -czf - -- */desc | base64 -w 76; printf \"\\nDB_END\\n\"'\n")
        receive(b"\\r?\\nDB_BEGIN\\r?\\n")
        b64=receive(b"\\r?\\nDB_END\\r?\\n")
        (OUT/"serial-metadata.txt").write_bytes(b64)
        data=base64.b64decode(b"".join(b64.split()),validate=True)
        if len(data)>4*1024*1024:
            raise RuntimeError("compressed metadata maximum exceeded")
        (OUT/"desc.tar.gz").write_bytes(data)
        (OUT/"provenance.json").write_text(json.dumps({"erofs_sha256":EXPECTED,"archive_sha256":hashlib.sha256(data).hexdigest(),"bytes":len(data),"scope":"verified installed image snapshot, metadata only, network none"},indent=2))
        print("ULTRA_PKG_METADATA_EXPORTED",OUT,len(data),flush=True)
    finally:
        if c is not None:
            c.close()
        if q.poll() is None:
            q.terminate()
            try:
                q.wait(timeout=10)
            except subprocess.TimeoutExpired:
                q.kill()
                q.wait()
