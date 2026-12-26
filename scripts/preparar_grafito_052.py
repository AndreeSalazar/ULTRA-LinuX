#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Stage the separated 0.52 experimental bundle; never activate stable or E."""
import argparse, hashlib, json, pathlib, shutil, os
ROOT=pathlib.Path(__file__).resolve().parents[1]
STAGE=ROOT/"build/grafito-052"
BASE=ROOT/"src/compositor-rust"
PREV={**json.loads((ROOT/"build/grafito-050/profile-050-sha256.json").read_text(encoding="utf8")), **json.loads((ROOT/"build/grafito-051/profile-051-sha256.json").read_text(encoding="utf8"))}
AUDIO="077758fcce53b5ab9e73c5e4443113ea619e9fea93d4f9ba2b00ca277c8ec528"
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
    a=p.parse_args()
    target=pathlib.Path("A:/ULTRA/GRAFITO").resolve(strict=True)
    for n,h in PREV.items():check(target/n,h)
    check(ROOT/"build/grafito-049/NotoColorEmoji.ttf",FONT);check(ROOT/"build/grafito-049/NotoColorEmoji-LICENSE.txt",LICENSE)
    binary=STAGE/"grafito-kms-lab";ELF=json.loads((STAGE/"build-artifact.json").read_text(encoding="utf8"))["grafito-kms-lab"];check(binary,ELF)
    launch=(target/"daily-051.sh").read_text(encoding="utf-8")
    launch=launch.replace("-051","-052").replace("Grafito 0.51","Grafito 0.52")
    launch=replace1(launch,'"$tmp/native-editor.py" "$tmp/lumen.rgba"','"$tmp/native-editor.py" "$tmp/ultra-sonido" "$tmp/lumen.rgba"')
    launch=replace1(launch,'cp "$base/native-editor-052.py" "$tmp/native-editor.py"','cp "$base/native-editor-052.py" "$tmp/native-editor.py"\ncp "$base/ultra-sonido-052" "$tmp/ultra-sonido"')
    launch=replace1(launch,'chmod 755 "$tmp/grafito-kms-lab" "$tmp/seat-supervisor.sh" "$tmp/native-editor.py"','chmod 755 "$tmp/grafito-kms-lab" "$tmp/seat-supervisor.sh" "$tmp/native-editor.py" "$tmp/ultra-sonido"')
    (STAGE/"daily-052.sh").write_text(launch,encoding="utf-8",newline="\n")
    asset_dir=ROOT/"build/grafito-wallpaper-lab"
    check(asset_dir/"lumen.rgba","1d1c9fc648d6e2b8130dc96467736606b9a23b4909f881c2b71abab9942a2993")
    check(asset_dir/"marea.rgba","cadf532c76742b6fd8870d785bf1b1cda9215aafde315ff016124aa8c317c2eb")
    sources={
       "lumen-052.rgba":asset_dir/"lumen.rgba",
       "marea-052.rgba":asset_dir/"marea.rgba",
       "seat-supervisor-052.sh":BASE/"kms-lab/seat-supervisor.sh",
       "grafito-kms-052":binary,
       "native-editor-052.py":BASE/"wayland-lab/native-editor.py",
       "ultra-sonido-052":ROOT/"src/rootfs/bin/ultra-sonido",
       "grafito-fonts-052.conf.in":BASE/"wayland-lab/grafito-fonts.conf.in",
       "NotoColorEmoji-052.ttf":ROOT/"build/grafito-049/NotoColorEmoji.ttf",
       "NotoColorEmoji-052-LICENSE.txt":ROOT/"build/grafito-049/NotoColorEmoji-LICENSE.txt"
    }
    check(sources["ultra-sonido-052"],AUDIO)
    for n,src in sources.items():shutil.copyfile(src,STAGE/n)
    assert ELF in (STAGE/"seat-supervisor-052.sh").read_text(encoding="utf8"),"supervisor must verify deployed ELF"

    manifest={n:sha(STAGE/n) for n in ["daily-052.sh",*sources]}
    (STAGE/"profile-052-sha256.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
    for n,h in manifest.items():print(h,n)
    if not a.install:return
    current=sha(target/"daily.sh")
    if current!=PREV["daily-050.sh"]:raise RuntimeError("Stable profile changed")
    for n,h in manifest.items():
        dest=target/n
        if dest.exists():check(dest,h)
    for n,h in manifest.items():
        dest=target/n
        if not dest.exists():shutil.copyfile(STAGE/n,dest)
        check(dest,h)
    for n,h in PREV.items():check(target/n,h)
    check(target/"daily.sh",current)
    print("GRAFITO_052_INSTALL_PASS; 050/051 preserved; active=False")
if __name__=="__main__":main()
