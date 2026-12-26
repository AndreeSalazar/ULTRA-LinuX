#!/usr/bin/env python3
"""Normalize isolated staging archives: no links outside a sibling regular file."""
import gzip, os, pathlib, sys
root=pathlib.Path(sys.argv[1]).resolve(strict=True)
if root.parent not in (pathlib.Path("/tmp/ultra-compress"),pathlib.Path("/tmp/ultra-zstd"),pathlib.Path("/tmp/ultra-xz-nls")) or not root.name.endswith("-stage"):
    raise ValueError("not the experimental stage")
for p in sorted(root.rglob("*")):
    if p.is_symlink():
        t=p.resolve(strict=True)
        if t.parent!=p.parent.resolve() or not t.is_file():
            raise ValueError(f"non-sibling symlink: {p}")
        if p.readlink().as_posix()!=t.name:
            p.unlink();p.symlink_to(t.name)
    elif p.is_file():
        p.chmod(0o755 if p.stat().st_mode&0o111 else 0o644)
    elif not p.is_dir():
        raise ValueError(f"special stage file: {p}")
man=root/"usr/share/man"
if man.is_dir():
    for p in sorted(man.rglob("*")):
        if p.is_file() and not p.is_symlink() and not p.name.endswith(".gz"):
            q=p.with_name(p.name+".gz")
            if not q.exists():
                q.write_bytes(gzip.compress(p.read_bytes(),mtime=0));q.chmod(0o644)
    for p in sorted(man.rglob("*")):
        if p.is_symlink() and not p.name.endswith(".gz"):
            q=p.with_name(p.name+".gz");t=p.resolve()
            target=t.with_name(t.name+".gz")
            if target.is_file() and not q.exists():q.symlink_to(target.name)
