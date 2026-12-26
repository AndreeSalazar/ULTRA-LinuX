#!/usr/bin/env python3
"""Reconstruct a flat metadata-only input for ultra-pkg. Never tar.extract()."""
import gzip
import hashlib
import io
import json
import pathlib
import re
import sys
import tarfile

def unpack(path):
    root = pathlib.Path(path)
    manifest = json.loads((root / "provenance.json").read_text())
    archive = root / "desc.tar.gz"
    with archive.open("rb") as f:
        compressed = f.read(4*1024*1024+1)
    if len(compressed)>4*1024*1024 or hashlib.sha256(compressed).hexdigest()!=manifest["archive_sha256"]:
        raise ValueError("metadata archive size/hash")
    with gzip.GzipFile(fileobj=io.BytesIO(compressed)) as f:
        raw=f.read(8*1024*1024+1)
    if len(raw)>8*1024*1024:
        raise ValueError("metadata tar too big")
    records={}
    total=0
    with tarfile.open(fileobj=io.BytesIO(raw),mode="r:") as tar:
        for m in tar:
            if (not m.isfile() or not re.fullmatch(r"[A-Za-z0-9@._+~:-]+/desc",m.name)
                or m.name in records or not 0<m.size<=65536 or len(records)>=4096):
                raise ValueError("invalid/duplicate archive entry")
            data=tar.extractfile(m).read(65537)
            if len(data)!=m.size:
                raise ValueError("size mismatch")
            total+=len(data)
            if total>4*1024*1024:
                raise ValueError("metadata limit")
            records[m.name]=data
    if not records:
        raise ValueError("empty archive")
    out=root/"desc"
    out.mkdir()
    for i, name in enumerate(sorted(records)):
        (out/f"{i:04d}.desc").write_bytes(records[name])
    print("ULTRA_PKG_DESC_READY",len(records),total,out)
if __name__=="__main__":
    unpack(sys.argv[1])
