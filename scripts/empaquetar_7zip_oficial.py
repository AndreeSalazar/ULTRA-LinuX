#!/usr/bin/env python3
"""Repackage the official 7-Zip console binary, not an ULTRA source build."""
import hashlib, io, json, pathlib, shutil, tarfile, urllib.request
from empaquetar_ultra import pack
BASE="https://github.com/ip7z/7zip/releases/download/26.06/"
FILES={
"7z2606-linux-x64.tar.xz":"2b539cf067b2ad48e1baa5093dbaa8818b73542d1222a0ffde9dc5f2922ea62e",
"7z2606-src.7z":"e0364d39e8208557d939472c9a12d02ed1c12f45ca402e3b408bcaa63b36dd93"}
def ensure(path,digest):
 if not path.exists():
  with urllib.request.urlopen(urllib.request.Request(BASE+path.name,headers={"User-Agent":"ULTRA-PKG"}),timeout=60) as r:
   blob=r.read(16*1024*1024+1)
  if len(blob)>16*1024*1024 or hashlib.sha256(blob).hexdigest()!=digest:raise ValueError("bad upstream download")
  with path.open("xb") as f:f.write(blob)
 blob=path.read_bytes()
 if hashlib.sha256(blob).hexdigest()!=digest:raise ValueError("bad source hash")
 return blob
def main():
 import argparse
 p=argparse.ArgumentParser(description=__doc__);p.add_argument("sources",type=pathlib.Path);p.add_argument("output",type=pathlib.Path);a=p.parse_args()
 a.sources.mkdir(exist_ok=True);a.output.mkdir(exist_ok=False)
 blobs={name:ensure(a.sources/name,digest) for name,digest in FILES.items()}
 provenance={"upstream":"7-Zip 26.06","method":"official Linux binary repackage; not rebuilt",
             "files":[{"url":BASE+n,"sha256":h,"bytes":len(blobs[n])} for n,h in FILES.items()]}
 def add(t,path,blob,mode=0o644):
  i=tarfile.TarInfo(path);i.size=len(blob);i.mode=mode;t.addfile(i,io.BytesIO(blob))
 with tarfile.open(a.output/"7zip.tar","x") as stage,tarfile.open(fileobj=io.BytesIO(blobs["7z2606-linux-x64.tar.xz"]),mode="r:xz") as source:
  seen=set()
  for m in source:
   if m.isdir():continue
   if not m.isfile() or m.name in seen or m.size>8*1024*1024:raise ValueError("bad archive entry")
   seen.add(m.name)
   b=source.extractfile(m).read()
   if m.name=="7zz":
    if b[:5]!=b"\x7fELF\x02":raise ValueError("not ELF64")
    add(stage,"usr/bin/7zz",b,0o755)
   elif m.name=="7zzs":continue  # avoid duplicate binary
   elif m.name=="License.txt":add(stage,"usr/share/licenses/7zip/License.txt",b)
   elif m.name in ("readme.txt","History.txt") or m.name.startswith("MANUAL/"):
    add(stage,"usr/share/doc/7zip/"+m.name,b)
   else:raise ValueError("unexpected upstream path")
  if not {"7zz","License.txt","readme.txt","History.txt"}<=seen:raise ValueError("missing package member")
  add(stage,"usr/share/doc/7zip/provenance.json",json.dumps(provenance,indent=2).encode())
 name="7zip";version="26.06-u1";artifact=f"{name}-{version}-x86_64.upkg"
 pack(a.output/"7zip.tar",a.output/artifact,name,version,"x86_64",FILES["7z2606-src.7z"])
 info=dict(name=name,version=version,architecture="x86_64",artifact=artifact,
  sha256=hashlib.sha256((a.output/artifact).read_bytes()).hexdigest(),size=(a.output/artifact).stat().st_size,
  source_sha256=FILES["7z2606-src.7z"],source_url=BASE+"7z2606-src.7z",
  license="LGPL-2.1-or-later AND BSD-2-Clause AND BSD-3-Clause AND LicenseRef-unRAR-restriction",
  runtime_abi=[],build_environment="Official upstream Linux x64 binary; release asset SHA256 verified; lab only")
 (a.output/"package.json").write_text(json.dumps(info,indent=2)+"\n",encoding="utf8")
 (a.output/"provenance.json").write_text(json.dumps(provenance,indent=2)+"\n",encoding="utf8")
if __name__=="__main__":main()
