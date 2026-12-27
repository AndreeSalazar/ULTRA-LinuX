#!/usr/bin/env python3
"""Lab transaction preview: authenticate packages and bind them to exact native plan.
No filesystem modification, installation, download, or changes to trust policy.
"""
import argparse, contextlib, hashlib, io, json, pathlib, re, subprocess
from verificar_indice_ultra import verify, read_bound, MAX_INDEX
HEX=re.compile(r"[0-9a-fA-F]{64}")

def pinned(path,expected,cap):
    if not HEX.fullmatch(expected):raise ValueError("invalid metadata pin")
    raw=read_bound(path,cap)
    if hashlib.sha256(raw).hexdigest()!=expected.lower():raise ValueError("metadata pin mismatch")
    return raw

def run(exe,*args):
    result=subprocess.run([str(exe),*map(str,args)],capture_output=True,timeout=60,check=False)
    if result.returncode:raise ValueError("ULTRA PKG rejected: "+result.stderr.decode(errors="replace")[:300])
    return result.stdout.decode("utf-8")

def plan(exe,catalog,snapshot,catalog_pin,snapshot_pin,index,signature,key,pin,floor,roots,openssl):
    raw_catalog=pinned(catalog,catalog_pin,4*1024*1024)
    raw_snapshot=pinned(snapshot,snapshot_pin,4*1024*1024)
    index_raw=read_bound(index,MAX_INDEX)
    # Previous independent signed-index verifier; no success marker until everything matches.
    with contextlib.redirect_stdout(io.StringIO()):
        signed=verify(index,signature,key,pin,floor,openssl)
    lookup={(r["name"],r["version"],r["architecture"]):r for r in signed["packages"]}
    recipes={f[0]:f for line in raw_catalog.decode("utf-8").splitlines() if line and not line.startswith("#")
             for f in [line.split("\t")] if len(f)==8}
    out=run(exe,"transicion",catalog,snapshot,*roots)
    if not out.splitlines() or not out.splitlines()[-1].startswith("ULTRA_PKG_TRANSITION "):
        raise ValueError("missing transition summary")
    native=[];borrowed=[]
    seen=set()
    for line in out.splitlines()[:-1]:
        f=line.split("\t")
        if len(f)!=6 or f[0]!="TRANSITION":raise ValueError("malformed plan")
        _,action,name,current,version,source=f
        if name in seen:raise ValueError("duplicate planned package")
        seen.add(name)
        recipe=recipes.get(name)
        if not recipe or recipe[1]!=version:raise ValueError("recipe identity mismatch")
        if action=="BASE_ARCH_EXACT":
            if recipe[2]!="arch" or current!=version:raise ValueError("incorrect borrowed pin")
            borrowed.append({"name":name,"version":version});continue
        if action not in ("ADD_CANDIDATE","REPLACE_CANDIDATE","SAME_VERSION_CANDIDATE") or recipe[2] not in ("upstream","ultra"):
            raise ValueError("invalid native action")
        record=lookup.get((name,version,"x86_64"))
        if record is None:raise ValueError("native package absent from authenticated index: "+name)
        if (source!=record["source_sha256"].lower() or recipe[4].lower()!=source
            or recipe[3]!=record["source_url"] or recipe[5]!=record["license"]):
            raise ValueError("source provenance does not match authenticated index: "+name)
        artifact=index.parent/record["artifact"]
        checked=run(exe,"verificar-paquete",artifact)
        if not checked.startswith(f"ULTRA_PKG_PACKAGE_PASS name={name} version={version} arch=x86_64 "):
            raise ValueError("unexpected native package identity")
        run(exe,"verificar-fuente",artifact,record["sha256"])
        native.append({"name":name,"from":None if current=="-" else current,"version":version,
                       "action":action,"artifact":record["artifact"],"sha256":record["sha256"],
                       "bytes":record["size"]})
    expected=f"native={len(native)} borrowed={len(borrowed)} "
    if not native or expected not in out.splitlines()[-1]:raise ValueError("plan count mismatch")
    if (raw_catalog!=pinned(catalog,catalog_pin,4*1024*1024) or raw_snapshot!=pinned(snapshot,snapshot_pin,4*1024*1024)
        or index_raw!=read_bound(index,MAX_INDEX)):
        raise ValueError("metadata changed during planning")
    return {"schema":"ULTRA-TRANSITION-PREVIEW-1","generation":signed["generation"],
            "expires_utc":signed["expires_utc"],"index_sha256":hashlib.sha256(index_raw).hexdigest(),
            "key_sha256":pin.lower(),"catalog_sha256":catalog_pin.lower(),"snapshot_sha256":snapshot_pin.lower(),
            "candidates":native,"borrowed_exact":borrowed,"candidate_bytes":sum(x["bytes"] for x in native),
            "scope":"authenticated lab artifacts; declared dependency frontier only; no activation or ABI guarantee"}

def main():
    a=argparse.ArgumentParser(description=__doc__)
    for name in ("exe","catalog","snapshot","index","signature","key"):a.add_argument(name,type=pathlib.Path)
    a.add_argument("pin");a.add_argument("floor",type=int);a.add_argument("roots",nargs="+")
    a.add_argument("--catalog-pin",required=True);a.add_argument("--snapshot-pin",required=True);a.add_argument("--openssl",default="openssl")
    x=a.parse_args()
    try:
        print(json.dumps(plan(x.exe,x.catalog,x.snapshot,x.catalog_pin,x.snapshot_pin,x.index,x.signature,x.key,x.pin,x.floor,x.roots,x.openssl),indent=2))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError) as e:
        print("ULTRA_TRANSITION_REJECT",e)
        raise SystemExit(2)
if __name__=="__main__":main()
