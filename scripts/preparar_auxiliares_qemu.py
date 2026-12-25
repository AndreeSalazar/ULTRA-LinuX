#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Bundle four reviewed native helpers and synthetic test fixtures for QEMU."""
from pathlib import Path
import tarfile

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "build"
TARGET = BUILD / "auxiliares-optimizados.tar"
files = {}
for crate, exe, location, wrapper in (
    ("medicion-rust", "ultra-medir-sesion-rust", "libexec", "ultra-medir-sesion"),
    ("usb-rust", "ultra-usb-watch", "bin", "ultra-usb"),
    ("portapapeles-rust", "ultra-portapapeles-vigilar", "bin", "ultra-portapapeles"),
    ("espacio-rust", "ultra-espacio-vigilar", "bin", "ultra-espacio"),
):
    files[f"usr/local/{location}/{exe}"] = BUILD / crate / exe
    files[f"usr/local/{location}/{wrapper}"] = ROOT / "src/rootfs/bin" / wrapper
    if crate != "portapapeles-rust":
        files[f"tmp/ultra-{crate}-tests"] = BUILD / crate / "pruebas-linux"
for name in ("probar_portapapeles_vigilar.py", "probar_portapapeles_instalado.py"):
    files["tmp/" + name] = ROOT / "scripts" / name
for name in ("usb", "espacio"):
    files[f"tmp/aux-pruebas/scripts/probar_{name}.py"] = ROOT / "scripts" / f"probar_{name}.py"
    files[f"tmp/aux-pruebas/src/rootfs/bin/ultra-{name}"] = ROOT / "src/rootfs/bin" / f"ultra-{name}"
for item in files.values():
    if not item.is_file() or item.is_symlink():
        raise SystemExit(f"Fuente ausente o redirigida: {item}")
# Refuse overwrite: each existing bundle is a reproducible test input.
with tarfile.open(TARGET, "x") as archive:
    for destination, source in files.items():
        info = archive.gettarinfo(str(source), destination)
        assert info.isreg()
        info.uid = info.gid = 0
        info.uname = info.gname = "root"
        info.mode = 0o755
        with source.open("rb") as stream:
            archive.addfile(info, stream)
print(TARGET, TARGET.stat().st_size)