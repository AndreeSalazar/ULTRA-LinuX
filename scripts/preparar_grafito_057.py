#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Build the experimental bundle and its power-aware menu for ULTRA 0.56."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import tarfile

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "src/compositor-rust"
OUT = ROOT / "build/grafito-057"
BASE = "688eab4dd7b96aec0b429730ad3f5bfd0c21350947a36674b7854137514ea748"
ELF = "da9ce27ec08e8c6a344a2c5781fb7292dac926ee2187f92f21779604256925c3"
EDITOR = "27a7a6bd9ba2e36279021675299f2e61b5fa045fee81020a213f00f70125e768"
TEMPLATE = "4c412a8969de568244e52bb7725a6c2122d93c6893fef8def49d70cc54d703aa"
PREFIX = "usr/local/libexec/grafito-experimental/"
MENU = "1bcb8a3e49725b76c8c4034f0f00335fae7de65ed94309649739161375039fcb"


def verified(path, expected, *, script=False):
    data = path.read_bytes()
    if script:
        data = data.replace(b"\r\n", b"\n")
    if sha256(data).hexdigest() != expected:
        raise ValueError(f"Unverified input {path.name}")
    return data


def main():
    binary = verified(OUT / "stage/grafito-kms-lab", ELF)
    editor = verified(SRC / "wayland-lab/native-editor.py", EDITOR, script=True)
    supervisor = verified(SRC / "kms-lab/seat-supervisor.sh", TEMPLATE, script=True)
    old = b"124b4a8b3fd1f17917b5aa6ca4046f86f522825d48b9e6e910bde4461eb435e5"
    if supervisor.count(old) != 1 or supervisor.count(b"GRAFITO KMS 0.55") != 1:
        raise ValueError("Unexpected supervisor template")
    supervisor = supervisor.replace(old, ELF.encode()).replace(b"GRAFITO KMS 0.55", b"GRAFITO KMS 0.57")
    files = {PREFIX + "grafito-kms-lab": binary, PREFIX + "native-editor.py": editor,
             PREFIX + "seat-supervisor.sh": supervisor, PREFIX + "version": b"0.57\n",
             "usr/local/libexec/ultra-menu": verified(ROOT / "src/rootfs/bin/ultra-menu", MENU, script=True)}
    stream = BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, data in files.items():
            entry = tarfile.TarInfo(name)
            entry.size = len(data)
            entry.mode = 0o644 if name == PREFIX + "version" else 0o755
            tar.addfile(entry, BytesIO(data))
    payload = stream.getvalue()
    manifest = {
        "scope": "laboratory_overlay_only", "base_erofs_sha256": BASE,
        "tar_sha256": sha256(payload).hexdigest(),
        "files": {k: sha256(v).hexdigest() for k, v in files.items()},
    }
    for name, data in [("grafito-menu-057.tar", payload),
                       ("menu-057.json", (json.dumps(manifest, indent=2) + "\n").encode())]:
        dest = OUT / name
        if dest.exists():
            if dest.read_bytes() != data:
                raise FileExistsError(dest)
        else:
            with dest.open("xb") as output:
                output.write(data)
    print("GRAFITO_057_OVERLAY_PASS", manifest["tar_sha256"])


if __name__ == "__main__":
    main()
