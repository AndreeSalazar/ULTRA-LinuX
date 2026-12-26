#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Stage and optionally activate the reversible Grafito 0.48 profile."""
import argparse, hashlib, json, pathlib, shutil, os
ROOT=pathlib.Path(__file__).resolve().parents[1]
STAGE=ROOT/"build/grafito-048-visual"
BASE=ROOT/"src/compositor-rust"
PREV={
    "daily-046.sh": "31b4cc0c47900272574bb7ae6fa611502fb49e354a2a6379ef1e7761d03327b9",
    "seat-supervisor-046.sh": "8abfda5dbfcdd662c9d314bc75cca345cef41a5fae25679f3b3df5ff302a1100",
    "grafito-kms-046": "e1a831cb50337ec48becedb7b1e0950a94dafdea27632ca7522b692c39804980",
    "native-editor-046.py": "0cd1efd125f055231f87bd0ada477c053652d4ca6af1921ca0b11dff83dbcd4e",
    "grafito-fonts-046.conf.in": "0642deec465ce8ffda7a3754ef9e4ca60f355be21d5a886c1a30c0cf0f457432",
    "NotoColorEmoji-046.ttf": "15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44",
    "NotoColorEmoji-046-LICENSE.txt": "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"
}
FONT="15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44"
LICENSE="6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"
ELF="58d35cc5ffc6cd0938342f883860779a1c8565cc61aa6dc16e4dcd75e220c189"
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
    check(STAGE/"NotoColorEmoji.ttf",FONT);check(STAGE/"NotoColorEmoji-LICENSE.txt",LICENSE)
    binary=STAGE/"grafito-kms-lab";check(binary,ELF)
    launch=(target/"daily-046.sh").read_text(encoding="utf-8")
    launch=launch.replace("-046","-048").replace("Grafito 0.46","Grafito 0.48")
    (STAGE/"daily-048.sh").write_text(launch,encoding="utf-8",newline="\n")
    sources={
       "seat-supervisor-048.sh":BASE/"kms-lab/seat-supervisor.sh",
       "grafito-kms-048":binary,
       "native-editor-048.py":BASE/"wayland-lab/native-editor.py",
       "grafito-fonts-048.conf.in":BASE/"wayland-lab/grafito-fonts.conf.in",
       "NotoColorEmoji-048.ttf":STAGE/"NotoColorEmoji.ttf",
       "NotoColorEmoji-048-LICENSE.txt":STAGE/"NotoColorEmoji-LICENSE.txt"
    }
    for n,src in sources.items():shutil.copyfile(src,STAGE/n)
    manifest={n:sha(STAGE/n) for n in ["daily-048.sh",*sources]}
    (STAGE/"profile-048-sha256.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
    for n,h in manifest.items():print(h,n)
    if not a.install:return
    current=sha(target/"daily.sh")
    if current not in (PREV["daily-046.sh"],manifest["daily-048.sh"]):raise RuntimeError("Current profile changed")
    for n,h in manifest.items():
        dest=target/n
        if dest.exists():check(dest,h)
    for n,h in manifest.items():
        dest=target/n
        if not dest.exists():shutil.copyfile(STAGE/n,dest)
        check(dest,h)
    for n,h in PREV.items():check(target/n,h)
    if a.activate and current!=manifest["daily-048.sh"]:
        tmp=target/"daily-048-activate.tmp"
        with tmp.open("xb") as f:
            f.write((STAGE/"daily-048.sh").read_bytes());f.flush();os.fsync(f.fileno())
        check(tmp,manifest["daily-048.sh"]);tmp.replace(target/"daily.sh")
    check(target/"daily.sh",manifest["daily-048.sh"] if a.activate else current)
    print("GRAFITO_048_INSTALL_PASS; 046 preserved; active="+str(a.activate))
if __name__=="__main__":main()
