#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Stage and optionally activate the reversible Grafito 0.46 profile."""
import argparse, hashlib, json, pathlib, shutil, os
ROOT=pathlib.Path(__file__).resolve().parents[1]
STAGE=ROOT/"build/grafito-046"
BASE=ROOT/"src/compositor-rust"
PREV={
 "daily-044.sh":"1f52dca07a9c4b928d34a114c39aee7618ce74dbc45f56fdbd9313bd46d75f52",
 "seat-supervisor-044.sh":"363ae27fa31421c8c996204724f18130ea5d8ce612100631deca806e75ec5295",
 "grafito-kms-044":"2c3afa51a3b402452b6e20bbaea4c9a698880a3e374600695492c9590a31e72b",
 "native-editor-044.py":"e68019a0121c69e4f7690ea9a8bb054d3c245ff103bff273d09ceffa70036b53",
}
FONT="15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44"
LICENSE="6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"
ELF="e1a831cb50337ec48becedb7b1e0950a94dafdea27632ca7522b692c39804980"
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
    binary=ROOT/"build/grafito-045/grafito-kms-lab";check(binary,ELF)
    launch=(target/"daily-044.sh").read_text(encoding="utf-8")
    launch=launch.replace("-044","-046").replace("Grafito 0.44","Grafito 0.46")
    launch=replace1(launch,'    rmdir "$tmp"','    rm -f "$tmp/fonts/NotoColorEmoji.ttf" "$tmp/grafito-fonts.conf"\n    if [ -d "$tmp/fonts" ]; then rmdir "$tmp/fonts"; fi\n    rmdir "$tmp"')
    marker='child=$'+'{tmp#/arch}'
    assets=[
        marker,
        'mkdir -m 755 "$tmp/fonts"',
        'cp "$base/NotoColorEmoji-046.ttf" "$tmp/fonts/NotoColorEmoji.ttf"',
        '[ "$(sha256sum "$tmp/fonts/NotoColorEmoji.ttf" | cut -d'+chr(39)+' '+chr(39)+' -f1)" = '+FONT+' ] || { echo "SHA fuente incorrecto"; exit 2; }',
        'sed "s|@GRAFITO_ASSET_DIR@|$child/fonts|g" "$base/grafito-fonts-046.conf.in" > "$tmp/grafito-fonts.conf"',
        'chmod 644 "$tmp/grafito-fonts.conf" "$tmp/fonts/NotoColorEmoji.ttf"'
    ]
    launch=replace1(launch,marker,"\n".join(assets))
    (STAGE/"daily-046.sh").write_text(launch,encoding="utf-8",newline="\n")
    sources={
       "seat-supervisor-046.sh":BASE/"kms-lab/seat-supervisor.sh",
       "grafito-kms-046":binary,
       "native-editor-046.py":BASE/"wayland-lab/native-editor.py",
       "grafito-fonts-046.conf.in":BASE/"wayland-lab/grafito-fonts.conf.in",
       "NotoColorEmoji-046.ttf":STAGE/"NotoColorEmoji.ttf",
       "NotoColorEmoji-046-LICENSE.txt":STAGE/"NotoColorEmoji-LICENSE.txt"
    }
    for n,src in sources.items():shutil.copyfile(src,STAGE/n)
    manifest={n:sha(STAGE/n) for n in ["daily-046.sh",*sources]}
    (STAGE/"profile-046-sha256.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf-8")
    for n,h in manifest.items():print(h,n)
    if not a.install:return
    current=sha(target/"daily.sh")
    if current not in (PREV["daily-044.sh"],manifest["daily-046.sh"]):raise RuntimeError("Current profile changed")
    for n,h in manifest.items():
        dest=target/n
        if dest.exists():check(dest,h)
    for n,h in manifest.items():
        dest=target/n
        if not dest.exists():shutil.copyfile(STAGE/n,dest)
        check(dest,h)
    for n,h in PREV.items():check(target/n,h)
    if a.activate and current!=manifest["daily-046.sh"]:
        tmp=target/"daily-046-activate.tmp"
        with tmp.open("xb") as f:
            f.write((STAGE/"daily-046.sh").read_bytes());f.flush();os.fsync(f.fileno())
        check(tmp,manifest["daily-046.sh"]);tmp.replace(target/"daily.sh")
    check(target/"daily.sh",manifest["daily-046.sh"] if a.activate else current)
    print("GRAFITO_046_INSTALL_PASS; 044 preserved; active="+str(a.activate))
if __name__=="__main__":main()
