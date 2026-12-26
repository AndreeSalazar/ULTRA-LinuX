#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Stage only Grafito 0.53. No physical disk writes."""
import hashlib,json,pathlib,shutil
ROOT=pathlib.Path(__file__).resolve().parents[1];BUILD=ROOT/"build";STAGE=BUILD/"grafito-053";OLD=BUILD/"grafito-052"
BASE=ROOT/"src/compositor-rust"
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def main():
    prior=json.loads((OLD/"profile-052-sha256.json").read_text(encoding="utf8"))
    for name,digest in prior.items():assert sha(OLD/name)==digest,(name,digest)
    compiled=json.loads((STAGE/"build-artifact.json").read_text(encoding="utf8"))
    for name,digest in compiled.items():assert sha(STAGE/name)==digest,(name,digest)
    binary=STAGE/"grafito-kms-lab"
    script=BASE/"kms-lab/seat-supervisor.sh"
    assert "GRAFITO KMS 0.53" in script.read_text(encoding="utf8") and sha(binary) in script.read_text(encoding="utf8"),"supervisor must verify exact ELF"
    launch=(OLD/"daily-052.sh").read_text(encoding="utf8").replace("-052","-053").replace("0.52","0.53")
    (STAGE/"daily-053.sh").write_text(launch,encoding="utf8",newline="\n")
    inputs={"grafito-kms-053":binary,"seat-supervisor-053.sh":script,"native-editor-053.py":BASE/"wayland-lab/native-editor.py","ultra-sonido-053":ROOT/"src/rootfs/bin/ultra-sonido","grafito-fonts-053.conf.in":BASE/"wayland-lab/grafito-fonts.conf.in"}
    for old in ("lumen","marea","NotoColorEmoji","NotoColorEmoji-LICENSE"):
        ext={"lumen":".rgba","marea":".rgba","NotoColorEmoji":".ttf","NotoColorEmoji-LICENSE":".txt"}[old]
        if old.endswith("-LICENSE"):
            old_name="NotoColorEmoji-052-LICENSE.txt";new_name="NotoColorEmoji-053-LICENSE.txt"
        else:old_name=old+"-052"+ext;new_name=old+"-053"+ext
        inputs[new_name]=OLD/old_name
    for name,path in inputs.items():shutil.copyfile(path,STAGE/name)
    manifest={name:sha(STAGE/name) for name in ["daily-053.sh",*inputs]}
    (STAGE/"profile-053-sha256.json").write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf8")
    print("GRAFITO_053_STAGE_PASS",json.dumps(manifest))
if __name__=="__main__":main()
