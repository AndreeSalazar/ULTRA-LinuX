#!/usr/bin/env python3
"""Canonicalize the disposable Bash stage, only regular files and sibling links."""
import gzip,pathlib,sys
root=pathlib.Path(sys.argv[1]).resolve(strict=True)
if root not in (pathlib.Path("/tmp/ultra-bash/bash-stage"),pathlib.Path("/tmp/ultra-patch/patch-stage"),pathlib.Path("/tmp/ultra-readline/readline-stage")):raise ValueError("invalid stage")
for p in sorted(root.rglob("*")):
    if p.is_symlink():
        target=p.resolve(strict=True)
        if not target.is_file() or target.parent!=p.parent.resolve():raise ValueError(f"non-sibling link {p}")
        if p.readlink().as_posix()!=target.name:p.unlink();p.symlink_to(target.name)
    elif p.is_file():p.chmod(0o755 if p.stat().st_mode&0o111 else 0o644)
    elif not p.is_dir():raise ValueError(f"unsupported type {p}")
for directory in (root/"usr/share/man",root/"usr/share/info"):
    if directory.is_dir():
        for p in sorted(directory.rglob("*")):
            if p.is_file() and not p.is_symlink() and not p.name.endswith(".gz"):
                q=p.with_name(p.name+".gz")
                if not q.exists():q.write_bytes(gzip.compress(p.read_bytes(),mtime=0));q.chmod(0o644)
        for p in sorted(directory.rglob("*")):
            if p.is_symlink() and not p.name.endswith(".gz"):
                q=p.with_name(p.name+".gz");t=p.resolve()
                target=t.with_name(t.name+".gz")
                if target.is_file() and not q.exists():q.symlink_to(target.name)
