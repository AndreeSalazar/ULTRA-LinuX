#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Stage and optionally activate the reversible Grafito 0.51 gaming candidate."""
import argparse, hashlib, json, pathlib, shutil, os
ROOT=pathlib.Path(__file__).resolve().parents[1]
STAGE=ROOT/"build/grafito-051"
BASE=ROOT/"src/compositor-rust"
PREV=json.loads((ROOT/"build/grafito-050/profile-050-sha256.json").read_text(encoding="utf8"))
FONT="15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44"
LICENSE="6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"

def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def check(p,h):
    if sha(p)!=h:raise RuntimeError("Hash mismatch: "+str(p))
def replace1(s,a,b):
    if s.count(a)!=1:raise RuntimeError("Unexpected launch script shape")
    return s.replace(a,b,1)
def main():
    p=argparse.ArgumentParser()
    p.add_argument("--install",action="store_true")
    p.add_argument("--activate",action="store_true")
    a=p.parse_args()
    if a.activate and not a.install:p.error("--activate requires --install")
    target=pathlib.Path("A:/ULTRA/GRAFITO").resolve(strict=True)
    for n,h in PREV.items():check(target/n,h)
    check(ROOT/"build/grafito-049/NotoColorEmoji.ttf",FONT);check(ROOT/"build/grafito-049/NotoColorEmoji-LICENSE.txt",LICENSE)
    binary=STAGE/"grafito-kms-lab";ELF=json.loads((STAGE/"build-artifact.json").read_text(encoding="utf8"))["grafito-kms-lab"];check(binary,ELF)
    launch=(target/"daily-050.sh").read_text(encoding="utf-8")
    launch=launch.replace("-050","-051").replace("Grafito 0.50","Grafito 0.51")
    (STAGE/"daily-051.sh").write_text(launch,encoding="utf-8",newline="\n")
    asset_dir=ROOT/"build/grafito-wallpaper-lab"
    check(asset_dir/"lumen.rgba","1d1c9fc648d6e2b8130dc96467736606b9a23b4909f881c2b71abab9942a2993")
    check(asset_dir/"marea.rgba","cadf532c76742b6fd8870d785bf1b1cda9215aafde315ff016124aa8c317c2eb")
    sources={
       "lumen-051.rgba":asset_dir/"lumen.rgba",
       "marea-051.rgba":asset_dir/"marea.rgba",
       "seat-supervisor-051.sh":BASE/"kms-lab/seat-supervisor.sh",
       "grafito-kms-051":binary,
       "native-editor-051.py":BASE/"wayland-lab/native-editor.py",
       "grafito-fonts-051.conf.in":BASE/"wayland-lab/grafito-fonts.conf.in",
       "NotoColorEmoji-051.ttf":ROOT/"build/grafito-049/NotoColorEmoji.ttf",
       "NotoColorEmoji-051-LICENSE.txt":ROOT/"build/grafito-049/NotoColorEmoji-LICENSE.txt"
    }
    for n,src in sources.items():shutil.copyfile(src,STAGE/n)
    assert ELF in (STAGE/"seat-supervisor-051.sh").read_text(encoding="utf8"),"supervisor must verify deployed ELF"

    manifest={n:sha(STAGE/n) for n in ["daily-051.sh",*sources]}
    (STAGE/"profile-051-sha256.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
    for n,h in manifest.items():print(h,n)
    if not a.install:return
    current=sha(target/"daily.sh")
    if current not in (PREV["daily-050.sh"],manifest["daily-051.sh"]):raise RuntimeError("Current profile changed")
    for n,h in manifest.items():
        dest=target/n
        if dest.exists():check(dest,h)
    for n,h in manifest.items():
        dest=target/n
        if not dest.exists():shutil.copyfile(STAGE/n,dest)
        check(dest,h)
    for n,h in PREV.items():check(target/n,h)
    if a.activate and current!=manifest["daily-051.sh"]:
        tmp=target/"daily-051-activate.tmp"
        with tmp.open("xb") as f:
            f.write((STAGE/"daily-051.sh").read_bytes());f.flush();os.fsync(f.fileno())
        check(tmp,manifest["daily-051.sh"]);tmp.replace(target/"daily.sh")
    check(target/"daily.sh",manifest["daily-051.sh"] if a.activate else current)
    print("GRAFITO_051_INSTALL_PASS; 050 preserved; active="+str(a.activate))
if __name__=="__main__":main()
