#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Stage and optionally activate the reversible Grafito 0.49 profile."""
import argparse, hashlib, json, pathlib, shutil, os
ROOT=pathlib.Path(__file__).resolve().parents[1]
STAGE=ROOT/"build/grafito-049"
BASE=ROOT/"src/compositor-rust"
PREV={
    "daily-048.sh": "1bc367d57e13a8c57a5134d824bbb25f1781c3a3325ebf297db12dc842c3c601",
    "seat-supervisor-048.sh": "44bc80ff02773e681eae827384311ff746eff037ef64ea2ad9f1b85c003b9bb5",
    "grafito-kms-048": "58d35cc5ffc6cd0938342f883860779a1c8565cc61aa6dc16e4dcd75e220c189",
    "native-editor-048.py": "d7a72c93e03ea522f5effbdcb6095ec3ab5f09b761e611c15ef3529f3cedb165",
    "grafito-fonts-048.conf.in": "0642deec465ce8ffda7a3754ef9e4ca60f355be21d5a886c1a30c0cf0f457432",
    "NotoColorEmoji-048.ttf": "15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44",
    "NotoColorEmoji-048-LICENSE.txt": "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"
}
FONT="15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44"
LICENSE="6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"
ELF="42748ee09cf3500bddfd5a0e8f354f631c74e1ec00ceb9592fa35484549b0cef"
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
    launch=(target/"daily-048.sh").read_text(encoding="utf-8")
    launch=launch.replace("-048","-049").replace("Grafito 0.48","Grafito 0.49")
    launch=replace1(launch,'    rm -f "$tmp/grafito-kms-lab" "$tmp/seat-supervisor.sh" "$tmp/informe.txt" "$tmp/native-editor.py"','    rm -f "$tmp/grafito-kms-lab" "$tmp/seat-supervisor.sh" "$tmp/informe.txt" "$tmp/native-editor.py" "$tmp/lumen.rgba" "$tmp/marea.rgba"')
    launch=replace1(launch,'cp "$base/native-editor-049.py" "$tmp/native-editor.py"','cp "$base/native-editor-049.py" "$tmp/native-editor.py"\ncp "$base/lumen-049.rgba" "$tmp/lumen.rgba"\ncp "$base/marea-049.rgba" "$tmp/marea.rgba"\nchmod 644 "$tmp/lumen.rgba" "$tmp/marea.rgba"')
    (STAGE/"daily-049.sh").write_text(launch,encoding="utf-8",newline="\n")
    asset_dir=ROOT/"build/grafito-wallpaper-lab"
    check(asset_dir/"lumen.rgba","1d1c9fc648d6e2b8130dc96467736606b9a23b4909f881c2b71abab9942a2993")
    check(asset_dir/"marea.rgba","cadf532c76742b6fd8870d785bf1b1cda9215aafde315ff016124aa8c317c2eb")
    sources={
       "lumen-049.rgba":asset_dir/"lumen.rgba",
       "marea-049.rgba":asset_dir/"marea.rgba",
       "seat-supervisor-049.sh":BASE/"kms-lab/seat-supervisor.sh",
       "grafito-kms-049":binary,
       "native-editor-049.py":BASE/"wayland-lab/native-editor.py",
       "grafito-fonts-049.conf.in":BASE/"wayland-lab/grafito-fonts.conf.in",
       "NotoColorEmoji-049.ttf":STAGE/"NotoColorEmoji.ttf",
       "NotoColorEmoji-049-LICENSE.txt":STAGE/"NotoColorEmoji-LICENSE.txt"
    }
    for n,src in sources.items():shutil.copyfile(src,STAGE/n)
    manifest={n:sha(STAGE/n) for n in ["daily-049.sh",*sources]}
    (STAGE/"profile-049-sha256.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
    for n,h in manifest.items():print(h,n)
    if not a.install:return
    current=sha(target/"daily.sh")
    if current not in (PREV["daily-048.sh"],manifest["daily-049.sh"]):raise RuntimeError("Current profile changed")
    for n,h in manifest.items():
        dest=target/n
        if dest.exists():check(dest,h)
    for n,h in manifest.items():
        dest=target/n
        if not dest.exists():shutil.copyfile(STAGE/n,dest)
        check(dest,h)
    for n,h in PREV.items():check(target/n,h)
    if a.activate and current!=manifest["daily-049.sh"]:
        tmp=target/"daily-049-activate.tmp"
        with tmp.open("xb") as f:
            f.write((STAGE/"daily-049.sh").read_bytes());f.flush();os.fsync(f.fileno())
        check(tmp,manifest["daily-049.sh"]);tmp.replace(target/"daily.sh")
    check(target/"daily.sh",manifest["daily-049.sh"] if a.activate else current)
    print("GRAFITO_049_INSTALL_PASS; 048 preserved; active="+str(a.activate))
if __name__=="__main__":main()
