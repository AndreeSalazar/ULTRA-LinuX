#!/usr/bin/env python3
"""Fetch and verify the exact upstream source sets used by the terminal family."""
import argparse, concurrent.futures, hashlib, json, pathlib, subprocess, urllib.request
ROOT=pathlib.Path(__file__).resolve().parents[1]
PIN="7C0135FB088AAF6C66C650B9BB5869F064EA74AB"
FAMILIES={"bash":("5.3","53",20),"readline":("8.3","83",6)}
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("family",choices=FAMILIES)
    p.add_argument("--gpg",default=r"C:\Program Files\Git\usr\bin\gpg.exe")
    x=p.parse_args()
    version,short,n=FAMILIES[x.family]
    root=ROOT/"build"/f"ultra-{x.family}-{version}.{n}-source"
    root.mkdir(exist_ok=True)
    base=f"https://ftp.gnu.org/gnu/{x.family}/"
    mirror=f"https://mirrors.ocf.berkeley.edu/gnu/{x.family}/"
    names=[f"{x.family}-{version}.tar.gz"]+[f"{x.family}-{version}-patches/{x.family}{short}-{i:03}" for i in range(1,n+1)]
    def get(name):
        target=root/pathlib.Path(name).name
        if target.exists():return target
        last=None
        for origin in (base,mirror,f"https://mirror.nju.edu.cn/gnu/{x.family}/"):
            try:
                with urllib.request.urlopen(origin+name,timeout=20) as r:
                    if not r.geturl().startswith("https://"):raise ValueError("insecure redirect")
                    b=r.read(12*1024*1024+1)
                if not 0<len(b)<=12*1024*1024:raise ValueError("source size")
                with target.open("xb") as f:f.write(b)
                return target
            except Exception as e:last=e
        raise RuntimeError(f"{name}: {last}")
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        for f in pool.map(get,[v for name in names for v in (name,name+".sig")]):print("FETCHED",f.name,flush=True)
    key=root/"chet-public.asc"
    if not key.exists():
        with urllib.request.urlopen("https://tiswww.case.edu/php/chet/gpgkey.asc",timeout=20) as r:b=r.read(65537)
        if not 0<len(b)<=65536 or b"BEGIN PGP PUBLIC KEY BLOCK" not in b:raise ValueError("invalid public key")
        with key.open("xb") as f:f.write(b)
    (root/"gnupg").mkdir(exist_ok=True)
    def gpg(*args):
        return subprocess.run([x.gpg,"--homedir","./gnupg","--batch","--no-auto-key-retrieve",*args],cwd=root,capture_output=True,timeout=30)
    gpg("--import",key.name)
    result=gpg("--with-colons","--fingerprint",PIN)
    if result.returncode or (":"+PIN+":").encode() not in result.stdout:raise ValueError("pinned key unavailable")
    proof=[]
    for name in names:
        f=root/pathlib.Path(name).name;sig=f.with_name(f.name+".sig")
        result=gpg("--status-fd","1","--verify",sig.name,f.name)
        status=result.stdout.decode(errors="replace")
        valid=[v.split() for v in status.splitlines() if v.startswith("[GNUPG:] VALIDSIG ")]
        if result.returncode or len(valid)!=1 or PIN not in (valid[0][2],valid[0][-1]) or any(v in status for v in ("EXPKEYSIG","REVKEYSIG","KEYEXPIRED")):
            raise RuntimeError(f"signature rejected {f.name}: {status[:500]}")
        proof.append(dict(url=base+name,name=f.name,sha256=hashlib.sha256(f.read_bytes()).hexdigest(),bytes=f.stat().st_size,signature_sha256=hashlib.sha256(sig.read_bytes()).hexdigest(),signer=valid[0][2]))
        print("SIGNATURE PASS",f.name,flush=True)
    manifest="".join(f'{v["sha256"]}  {v["name"]}\n' for v in proof).encode("ascii")
    (root/"sources.sha256").write_bytes(manifest)
    (root/"provenance.json").write_text(json.dumps(dict(primary_fingerprint=PIN,key_url="https://tiswww.case.edu/php/chet/gpgkey.asc",source_set_sha256=hashlib.sha256(manifest).hexdigest(),files=proof),indent=2),encoding="utf8",newline="\n")
    print("ULTRA_GNU_TERMINAL_SIGNATURES_PASS",x.family,len(proof),flush=True)
if __name__=="__main__":main()
