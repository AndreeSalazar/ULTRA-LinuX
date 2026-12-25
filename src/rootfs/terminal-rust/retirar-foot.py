#!/usr/bin/python3
# SPDX-License-Identifier: GPL-2.0-only
"""Remove only the Foot package in a disposable ULTRA staging root.
Never touch user homes, other package files, or physical disks.
"""
from pathlib import Path, PurePosixPath
import os, re, sys, subprocess

def sections(path):
    out={}
    for block in path.read_text(encoding="utf-8").strip().split("\n\n"):
        if not block.strip():continue
        name,*values=block.splitlines()
        out[name.strip("%")]=values
    return out

def remove(root):
    root=Path(root).resolve()
    if os.geteuid()!=0 or root not in (Path("/"),Path("/tmp/etapa/raiz")):
        raise ValueError("raiz de laboratorio no permitida")
    if root==Path("/") and not Path("/run/ultra-terminal-laboratorio").is_file():
        raise ValueError("falta marca de VM desechable")
    if not (root/"ULTRA-SISTEMA").is_file():
        raise ValueError("base ULTRA no verificada")
    db=root/"var/lib/pacman/local"
    packages={}
    for d in db.iterdir():
        if not d.is_dir() or d.is_symlink() or not (d/"desc").is_file(): continue
        rec=sections(d/"desc")
        name=rec.get("NAME",[""])[0]
        if name: packages[name]=(d,rec)
    if "foot" in packages:
        pkg,rec=packages["foot"]
        reverse=[name for name,(_,r) in packages.items() if name!="foot" and any(re.split(r"[<>=]",x)[0]=="foot" for x in r.get("DEPENDS",[]))]
        if reverse: raise ValueError("dependientes de Foot: "+",".join(reverse))
        if Path("/usr/bin/pacman").is_file():
            subprocess.run(["/usr/bin/pacman","--root",str(root),"--dbpath",str(db),"-R","--noconfirm","foot"],check=True)
        else:
            # Minimal ULTRA image has a package database but may not ship pacman.
            # Remove exactly unique files listed by this installed package.
            owned=set(sections(pkg/"files").get("FILES",[]))
            others=set()
            for name,(d,_) in packages.items():
                if name!="foot" and (d/"files").is_file():
                    others.update(sections(d/"files").get("FILES",[]))
            targets=[]
            for f in sorted(owned-others):
                if f.endswith("/"):continue
                rel=PurePosixPath(f)
                if rel.is_absolute() or ".." in rel.parts or not rel.parts or rel.parts[0] not in ("usr","etc"):
                    raise ValueError("ruta de paquete inesperada: "+f)
                if rel.parts[0]=="etc" and rel.parts[:2]!=("etc","foot") and rel.parts[:3]!=("etc","xdg","foot"):
                    raise ValueError("ruta de configuracion inesperada: "+f)
                dest=root.joinpath(*rel.parts)
                if not dest.parent.resolve().is_relative_to(root):
                    raise ValueError("ruta redirigida")
                if dest.is_symlink() or dest.is_file():targets.append(dest)
                elif dest.exists():raise ValueError("tipo de archivo inesperado")
            assert (root/"usr/bin/foot") in targets
            metadata=list(pkg.iterdir())
            if any(not (f.is_file() or f.is_symlink()) for f in metadata):raise ValueError("metadatos no regulares")
            for dest in targets:dest.unlink()
            for f in metadata:f.unlink()
            pkg.rmdir()
            print("Foot archivos retirados:",len(targets),flush=True)
    if (root/"usr/bin/foot").exists() or (root/"usr/bin/foot").is_symlink():
        raise ValueError("Foot antiguo sigue instalado")
    alias=root/"usr/local/bin/foot"
    if alias.is_symlink():
        if os.readlink(alias)!="ultra-terminal":raise ValueError("alias inesperado")
    elif alias.exists():raise ValueError("colision con alias")
    else:alias.symlink_to("ultra-terminal")
    if not (root/"usr/local/bin/ultra-terminal").is_file():raise ValueError("falta terminal Rust")
    print("SOLO TERMINAL RUST; alias EFI -> ultra-terminal",flush=True)

if __name__=="__main__":
    remove(sys.argv[1])
