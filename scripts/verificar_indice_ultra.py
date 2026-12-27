#!/usr/bin/env python3
"""Signed UPKG lab index, explicit trusted key pin and generation floor.
No downloads, package execution, installation, or changes to trust policy.
"""
import argparse, datetime as dt, hashlib, json, pathlib, re, subprocess, struct, tempfile
MAX_INDEX=1024*1024
MAX_PACKAGE=257*1024*1024
def read_bound(p,cap):
    with p.open("rb") as f:data=f.read(cap+1)
    if len(data)>cap:raise ValueError("size limit")
    return data
def digest(data):return hashlib.sha256(data).hexdigest()
def unique(pairs):
    d={}
    for k,v in pairs:
        if k in d:raise ValueError("duplicate JSON key")
        d[k]=v
    return d
def openssl(tool,args):
    r=subprocess.run([str(tool),*map(str,args)],capture_output=True,timeout=30,check=False)
    if r.returncode:raise ValueError("OpenSSL verification failed")
    return r.stdout
def verify(index,signature,key,expected_key_hash,floor,tool):
    raw=read_bound(index,MAX_INDEX)
    sig=read_bound(signature,64)
    if len(sig)!=64 or not re.fullmatch(r"[a-fA-F0-9]{64}",expected_key_hash):raise ValueError("bad signature/key pin")
    key_raw=read_bound(key,4096)
    with tempfile.TemporaryDirectory(prefix="ultra-index-") as tmp:
        root=pathlib.Path(tmp)
        i,s,k=root/"index.json",root/"index.sig",root/"public.pem"
        i.write_bytes(raw);s.write_bytes(sig);k.write_bytes(key_raw)
        der=openssl(tool,["pkey","-pubin","-in",k,"-outform","DER"])
        if len(der)!=44 or der[:12]!=bytes.fromhex("302a300506032b6570032100") or digest(der)!=expected_key_hash.lower():
            raise ValueError("untrusted or non-Ed25519 key")
        openssl(tool,["pkeyutl","-verify","-pubin","-inkey",k,"-rawin","-in",i,"-sigfile",s])
    if raw!=read_bound(index,MAX_INDEX) or sig!=read_bound(signature,64) or key_raw!=read_bound(key,4096):
        raise ValueError("signed inputs changed")
    d=json.loads(raw,object_pairs_hook=unique)
    if set(d)!={"schema","generation","expires_utc","packages"} or d["schema"]!="ULTRA-INDEX-1":
        raise ValueError("index schema")
    g=d["generation"]
    if type(g)!=int or not 1<=floor<=g<=2**53-1:raise ValueError("rollback floor")
    expiry=dt.datetime.strptime(d["expires_utc"],"%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=dt.timezone.utc)
    if expiry<=dt.datetime.now(dt.timezone.utc):raise ValueError("expired index")
    packages=d["packages"]
    if not isinstance(packages,list) or not 1<=len(packages)<=4096:raise ValueError("package count")
    seen=set()
    artifacts=set()
    expected={"name","version","architecture","artifact","sha256","size","source_sha256","source_url","license","runtime_abi","build_environment"}
    for p in packages:
        if not isinstance(p,dict) or set(p)!=expected:raise ValueError("package fields")
        for k in ("name","version","architecture"):
            if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+:-]{0,127}",p[k]):raise ValueError("identity")
        identity=(p["name"],p["version"],p["architecture"])
        if identity in seen:raise ValueError("duplicate package")
        seen.add(identity)
        a=p["artifact"]
        if a in artifacts:raise ValueError("duplicate artifact")
        artifacts.add(a)
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+-]{0,180}\.upkg",a):raise ValueError("unsafe artifact name")
        for k in ("sha256","source_sha256"):
            if not re.fullmatch(r"[a-fA-F0-9]{64}",p[k]):raise ValueError("bad SHA")
        if type(p["size"])!=int or not 12<=p["size"]<=MAX_PACKAGE:raise ValueError("package size")
        if not p["source_url"].startswith("https://") or not p["license"] or not p["build_environment"] or not isinstance(p["runtime_abi"],list):
            raise ValueError("missing provenance")
        artifact=index.parent/a
        if artifact.is_symlink() or not artifact.is_file():raise ValueError("invalid artifact file")
        with artifact.open("rb") as f:
            header=f.read(12)
            if len(header)!=12 or header[:8]!=b"UPKG\0\x01\r\n":raise ValueError("bad UPKG magic")
            n=struct.unpack("<I",header[8:])[0]
            if not 0<n<=MAX_INDEX:raise ValueError("UPKG manifest length")
            manifest=f.read(n)
            declared=manifest.split(b"\n",1)[0].decode("ascii").split("\t")
            if len(manifest)!=n or declared!=["ULTRA-PKG-1",p["name"],p["version"],p["architecture"],p["source_sha256"].lower()]:raise ValueError("UPKG identity mismatch")
            f.seek(0)
            h=hashlib.sha256();size=0
            while b:=f.read(65536):
                size+=len(b)
                if size>p["size"]:raise ValueError("artifact size")
                h.update(b)
        if size!=p["size"] or h.hexdigest()!=p["sha256"].lower():raise ValueError("artifact hash mismatch")
    print(f"ULTRA_INDEX_SIGNATURE_PASS generation={g} packages={len(packages)} key_sha256={digest(der)}")
    return d
if __name__=="__main__":
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument("index",type=pathlib.Path);a.add_argument("signature",type=pathlib.Path)
    a.add_argument("key",type=pathlib.Path);a.add_argument("pin");a.add_argument("floor",type=int)
    a.add_argument("--openssl",default="openssl")
    o=a.parse_args()
    try:verify(o.index,o.signature,o.key,o.pin,o.floor,o.openssl)
    except (ValueError,OSError,TypeError,KeyError,subprocess.SubprocessError) as e:
        print("ULTRA_INDEX_REJECT",e)
        raise SystemExit(2)
