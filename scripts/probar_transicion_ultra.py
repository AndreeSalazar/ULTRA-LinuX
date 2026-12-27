#!/usr/bin/env python3
"""Real signed lab index; negative tests use copies, no private key or system volume."""
import argparse, contextlib, hashlib, io, pathlib, shutil, tempfile
from planificar_transicion_ultra import plan
def main():
    a=argparse.ArgumentParser()
    for n in ("exe","catalog","snapshot","index","signature","key"):a.add_argument(n,type=pathlib.Path)
    a.add_argument("pin");a.add_argument("--openssl",default="openssl")
    x=a.parse_args()
    sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
    args=dict(exe=x.exe,catalog=x.catalog,snapshot=x.snapshot,catalog_pin=sha(x.catalog),
              snapshot_pin=sha(x.snapshot),index=x.index,signature=x.signature,key=x.key,pin=x.pin,
              floor=3,roots=["make","zstd","bzip2"],openssl=x.openssl)
    result=plan(**args)
    assert len(result["candidates"])==6 and len(result["borrowed_exact"])==4
    def reject(**changes):
        try:plan(**(args|changes))
        except (ValueError,OSError):return
        raise AssertionError("invalid test accepted")
    reject(pin="0"*64)
    reject(catalog_pin="0"*64)
    reject(snapshot_pin="0"*64)
    reject(floor=4)
    reject(roots=["glibc"])
    with tempfile.TemporaryDirectory(prefix="ultra-transicion-test-") as t:
        root=pathlib.Path(t)
        for src in [x.index,x.signature,*(x.index.parent/r["artifact"] for r in result["candidates"])]:
            shutil.copyfile(src,root/src.name)
        sig=root/x.signature.name
        raw=sig.read_bytes();sig.write_bytes(bytes([raw[0]^1])+raw[1:])
        reject(index=root/x.index.name,signature=sig)
        sig.write_bytes(raw)
        artifact=root/result["candidates"][0]["artifact"]
        with artifact.open("r+b") as f:f.seek(-1,2);b=f.read(1);f.seek(-1,2);f.write(bytes([b[0]^1]))
        reject(index=root/x.index.name,signature=sig)
    print("ULTRA_TRANSITION_SIGNED_TEST_PASS valid=1 rejected=7")
if __name__=="__main__":main()
