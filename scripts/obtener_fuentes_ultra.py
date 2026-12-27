#!/usr/bin/env python3
"""Pinned, data-only Open Font License packages for ULTRA. No system install."""
import hashlib, io, json, pathlib, re, subprocess, tarfile, urllib.parse, urllib.request
from empaquetar_ultra import pack
ROOT = pathlib.Path(__file__).resolve().parents[1]
GOOGLE = "https://raw.githubusercontent.com/google/fonts/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/"
EMOJI = "https://raw.githubusercontent.com/googlefonts/noto-emoji/8998f5dd683424a73e2314a8c1f1e359c19e8742/fonts/"
# Each blob identity is pinned to the corresponding official Git revision.
FAMILIES = {
 "ultra-emoji": (EMOJI, "", [
  ("NotoColorEmoji.ttf", "943741df1e37aa3ee3b5afc9129843fd8d81908c"),
  ("LICENSE", "d952d62c065f3f35fb83a173496e90b21525aef3")]),
 "ultra-symbols": (GOOGLE, "notosanssymbols2/", [
  ("NotoSansSymbols2-Regular.ttf", "caf89dd0e60e23ac39ce18da823095959d409437"),
  ("OFL.txt", "7c95767f5c669c448148e7e6c8fc4ee2c85128b1")]),
 "ultra-terminal-font": (GOOGLE, "jetbrainsmono/", [
  ("JetBrainsMono[wght].ttf", "aa310be8b717fe3774f9444dd89d5f4101cc6d10"),
  ("JetBrainsMono-Italic[wght].ttf", "5210f7350c95eef62d53de85b5953f4d5ff022ec"),
  ("OFL.txt", "821a3dac22aff15a1f1c9689a1d79c45bb58ca39")]),
 "ultra-office-fonts": (GOOGLE, "arimo/", [
  ("Arimo[wght].ttf", "428b8cb4539e4910832f64384b53ae73de91e423"),
  ("Arimo-Italic[wght].ttf", "2d2519e651227ab7c6bb6c9d1722529291a1f626"),
  ("OFL.txt", "d610cd5937b2dad697afc36c3853626b034dc62d")]),
 "ultra-text-fonts": (GOOGLE, "notoserif/", [
  ("NotoSerif[wdth,wght].ttf", "7664d59c95d6c589f7b15017a218f7a42b93f86d"),
  ("NotoSerif-Italic[wdth,wght].ttf", "0e60f3e9248b524e6c9a28d38fbfc147463b1f5a"),
  ("OFL.txt", "6843f31878c9945e1e71e1baa275546b4eefead8")]),
}
def sha(b): return hashlib.sha256(b).hexdigest()
def fetch(url, expected):
    req=urllib.request.Request(url, headers={"User-Agent":"ULTRA-PKG-fonts"})
    with urllib.request.urlopen(req,timeout=60) as r:
        if urllib.parse.urlparse(r.url).scheme != "https": raise ValueError("non-HTTPS")
        data=r.read(32*1024*1024+1)
    if len(data)>32*1024*1024: raise ValueError("oversized blob")
    if hashlib.sha1(f"blob {len(data)}\0".encode()+data).hexdigest()!=expected:
        raise ValueError("unexpected git blob identity")
    return data
def add(t,path,data):
    info=tarfile.TarInfo(path);info.mode=0o644;info.size=len(data)
    t.addfile(info,io.BytesIO(data))
def main():
    import argparse
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("out",type=pathlib.Path);a=p.parse_args()
    a.out.mkdir(parents=True,exist_ok=False)
    records=[]; provenance=[]
    for name,(base,sub,files) in FAMILIES.items():
        stage=a.out/(name+".tar");source=[]
        with tarfile.open(stage,"x") as t:
            for filename,blob in files:
                url=base+sub+urllib.parse.quote(filename)
                data=fetch(url,blob)
                entry={"url":url,"git_blob":blob,"sha256":sha(data),"size":len(data)}
                source.append(entry)
                if filename.endswith(".ttf"):
                    if data[:4] not in (b"\x00\x01\x00\x00",b"OTTO"):raise ValueError("not a font")
                    safe=re.sub(r"\[.*?\]","-Variable",filename)
                    path=f"usr/share/fonts/ultra/{name}/{safe}"
                else:
                    if b"OPEN FONT LICENSE" not in data.upper():raise ValueError("license missing")
                    path=f"usr/share/licenses/{name}/OFL.txt"
                add(t,path,data)
                print("DOWNLOAD_PASS",name,filename,len(data),flush=True)
            canonical=json.dumps(source,sort_keys=True,separators=(",",":")).encode()
            add(t,f"usr/share/doc/{name}/sources.json",canonical)
        digest=sha(canonical);version="20261227-u1";artifact=f"{name}-{version}-any.upkg"
        pack(stage,a.out/artifact,name,version,"any",digest)
        payload=(a.out/artifact).read_bytes()
        records.append(dict(name=name,version=version,architecture="any",artifact=artifact,
            sha256=sha(payload),size=len(payload),source_sha256=digest,source_url=base+sub,license="OFL-1.1",
            runtime_abi=[],build_environment="ULTRA lab; immutable upstream Git blobs; no upstream signature"))
        provenance.extend(source)
    (a.out/"sources.json").write_text(json.dumps(provenance,indent=2)+"\n",encoding="utf-8")
    (a.out/"index.json").write_text(json.dumps({"schema":"ULTRA-INDEX-1","generation":7,
        "expires_utc":"2027-01-02T10:04:04Z","packages":records},indent=2)+"\n",encoding="utf-8")
if __name__=="__main__":main()
