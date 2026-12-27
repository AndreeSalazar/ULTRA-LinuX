#!/usr/bin/env python3
"""Convert an isolated stage tar to canonical UPKG v1 without extracting entries."""
import argparse, hashlib, pathlib, re, struct, tarfile
LIMIT=256*1024*1024
COMPONENT=re.compile(r"[A-Za-z0-9._+@-]{1,128}")
def component(x):
    return x not in (".","..") and COMPONENT.fullmatch(x) is not None
def path_ok(x):
    return x.startswith("usr/") and len(x)<=512 and all(component(p) for p in x.split("/"))
def pack(source, output, name, version, arch, source_hash):
    if not all(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+@:-]{0,127}",s) for s in (name,version,arch)):
        raise ValueError("invalid identity")
    if not re.fullmatch(r"[a-fA-F0-9]{64}",source_hash):
        raise ValueError("invalid source SHA")
    data={}; seen=set(); total=0
    if source.stat().st_size>LIMIT+8*1024*1024:
        raise ValueError("oversized tar")
    with tarfile.open(source,"r:") as t:
        for m in t:
            p=m.name.rstrip("/")
            if p in seen or len(seen)>=8192 or (p!="usr" and not path_ok(p)):
                raise ValueError("unsafe or duplicate member")
            seen.add(p)
            if m.isdir():continue
            if len(data)>=4096:raise ValueError("entry limit")
            if m.isfile() and m.mode in (0o644,0o755):
                total+=m.size
                if total>LIMIT or m.size<0:raise ValueError("payload limit")
                b=t.extractfile(m).read(m.size+1)
                if len(b)!=m.size:raise ValueError("truncated member")
                data[p]=("F",f"{m.mode:04o}",b,hashlib.sha256(b).hexdigest(),"-")
            elif m.issym() and component(m.linkname):
                data[p]=("L","0777",b"","-",m.linkname)
            else:raise ValueError("unsupported member")
    if not data:raise ValueError("empty payload")
    for p,(kind,_,_,_,target) in data.items():
        parts=p.split("/")
        if any("/".join(parts[:i]) in data for i in range(1,len(parts))):
            raise ValueError("file/link ancestor")
        if kind=="L" and data.get(p.rsplit("/",1)[0]+"/"+target,("?",))[0]!="F":
            raise ValueError("link target must be local regular file")
    header=f"ULTRA-PKG-1\t{name}\t{version}\t{arch}\t{source_hash.lower()}\n"
    manifest=header+"".join(f"{kind}\t{mode}\t{len(b)}\t{sha}\t{p}\t{target}\n"
        for p,(kind,mode,b,sha,target) in sorted(data.items()))
    manifest=manifest.encode("ascii")
    if len(manifest)>1024*1024:raise ValueError("manifest limit")
    with output.open("xb") as f:
        f.write(b"UPKG\0\x01\r\n")
        f.write(struct.pack("<I",len(manifest)))
        f.write(manifest)
        for p,(_,_,b,_,_) in sorted(data.items()):
            f.write(b)
    print("ULTRA_PKG_PACKED",output,len(data),total)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("tar",type=pathlib.Path);p.add_argument("output",type=pathlib.Path)
    p.add_argument("--name",required=True);p.add_argument("--version",required=True);p.add_argument("--arch",required=True)
    p.add_argument("--source-sha256",required=True);a=p.parse_args()
    pack(a.tar,a.output,a.name,a.version,a.arch,a.source_sha256)
