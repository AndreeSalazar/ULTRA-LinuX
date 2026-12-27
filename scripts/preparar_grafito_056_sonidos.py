#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Create a verified Grafito Ónix asset stage only; never mount/install boot media."""
import argparse
import hashlib
import json
import shutil
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
EVENTS=("inicio","captura","critico","juego","juego-salir","ventana-abrir",
        "ventana-cerrar","escritorio","aviso","menu","volumen","portapapeles","proceso","error")
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--output",default="build/grafito-056/lote-m-assets")
    args=parser.parse_args()
    output=(ROOT/args.output).resolve();base=(ROOT/"build/grafito-056").resolve()
    if not output.is_relative_to(base) or output==base or output.exists():
        parser.error("use a new directory within build/grafito-056")
    desktop=ROOT/"src/rootfs/desktop"
    files={
       "usr/local/libexec/grafito-experimental/native-editor.py":(ROOT/"src/compositor-rust/wayland-lab/native-editor.py",0o755),
       "usr/local/bin/ultra-personalizar":(ROOT/"src/rootfs/bin/ultra-personalizar",0o755),
       "etc/ultra/grafito-mako.conf":(desktop/"grafito-mako.conf",0o644),
       "etc/ultra/archivos-onix.css":(desktop/"archivos-onix.css",0o644),
       "etc/ultra/archivos-fluent.css":(desktop/"archivos-fluent.css",0o644),
       "etc/ultra/grafito-mako-fluent.conf":(desktop/"grafito-mako-fluent.conf",0o644),
       "etc/ultra/archivos-nacar.css":(desktop/"archivos-nacar.css",0o644),
       "etc/ultra/grafito-mako-nacar.conf":(desktop/"grafito-mako-nacar.conf",0o644),
       "usr/local/bin/ultra-archivos":(ROOT/"src/rootfs/bin/ultra-archivos",0o755),
    }
    for event in EVENTS:
        files[f"etc/ultra/sonido-onix-{event}.wav"]=(desktop/f"sonido-onix-{event}.wav",0o644)
    manifest={}
    for rel,(src,mode) in files.items():
        if src.is_symlink() or not src.is_file():raise ValueError(src.name)
        raw=src.read_bytes()
        if mode==0o755:
            if not raw.startswith(b"#!/") or b"\r\n" in raw:raise ValueError("script not LF/shebang")
        manifest[rel]={"sha256":hashlib.sha256(raw).hexdigest(),"bytes":len(raw),"mode":oct(mode)}
    output.mkdir(parents=True)
    for rel,(src,_) in files.items():
        dst=output/"payload"/rel;dst.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(src,dst)
        if hashlib.sha256(dst.read_bytes()).hexdigest()!=manifest[rel]["sha256"]:raise ValueError(rel)
    (output/"manifest.json").write_text(json.dumps({"scope":"stage_only","files":manifest},indent=2)+"\n",encoding="utf8")
    print(f"GRAFITO_ONIX_ASSET_STAGE_PASS files={len(manifest)} bytes={sum(x['bytes'] for x in manifest.values())}")
if __name__=="__main__":main()
