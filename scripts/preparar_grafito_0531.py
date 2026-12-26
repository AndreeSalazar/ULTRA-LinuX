#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Build an isolated 0.53.1 visual profile using verified 0.53 ELF."""
from pathlib import Path
import hashlib, json, shutil
root=Path(__file__).resolve().parents[1];build=root/"build";old=build/"grafito-053";new=build/"grafito-053-onix"
def sha(path):
    with path.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
manifest=json.loads((old/"profile-053-sha256.json").read_text(encoding="utf8"))
for name,digest in manifest.items():assert sha(old/name)==digest,name
new.mkdir(exist_ok=True)
for name in manifest:
    if name not in ("native-editor-053.py","seat-supervisor-053.sh","daily-053.sh","ultra-sonido-053"):shutil.copyfile(old/name,new/name)
(root/"src/compositor-rust/wayland-lab/native-editor.py").read_text(encoding="utf8")
shutil.copyfile(root/"src/compositor-rust/wayland-lab/native-editor.py",new/"native-editor-053.py")
shutil.copyfile(root/"src/compositor-rust/kms-lab/seat-supervisor.sh",new/"seat-supervisor-053.sh")
shutil.copyfile(root/"src/rootfs/bin/ultra-sonido",new/"ultra-sonido-053")
assert "GRAFITO KMS 0.53.1" in (new/"seat-supervisor-053.sh").read_text(encoding="utf8")
assert manifest["grafito-kms-053"] in (new/"seat-supervisor-053.sh").read_text(encoding="utf8")
assert sha(new/"ultra-sonido-053") in (new/"seat-supervisor-053.sh").read_text(encoding="utf8")
for name in ("native-editor-053.py","seat-supervisor-053.sh","ultra-sonido-053"):
    data=(new/name).read_bytes();assert data.startswith(b"#!") and b"\r\n" not in data, ("invalid Linux line endings",name)
(new/"daily-053.sh").write_text((old/"daily-053.sh").read_text(encoding="utf8").replace("0.53","0.53.1"),encoding="utf8",newline="\n")
result={n:sha(new/n) for n in manifest}
assert all(result[n]==manifest[n] for n in manifest if n not in ("native-editor-053.py","seat-supervisor-053.sh","daily-053.sh","ultra-sonido-053"))
(new/"profile-053-sha256.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf8")
print("GRAFITO_ONIX_ECLIPSE_STAGE_PASS",json.dumps(result))
