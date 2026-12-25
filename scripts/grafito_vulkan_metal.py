#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Physical Vulkan probe; no KMS, no change to the existing desktop."""
import hashlib, os, pathlib, platform, shutil, subprocess, tempfile
root=pathlib.Path(__file__).resolve().parent
if platform.system()!="Linux" or os.geteuid()==0:
    raise SystemExit("Ejecutar en ULTRA como usuario normal, sin sudo")
source=root/"grafito-vulkan-lab"
sha="a0bf65f0620ee62e1e751af8c091b99fd48618ff47d9fb9f4397e818bc546c8a"
if hashlib.sha256(source.read_bytes()).hexdigest()!=sha:
    raise SystemExit("SHA256 de Vulkan no coincide")
with tempfile.TemporaryDirectory(prefix="grafito-vulkan-",dir="/tmp") as tmp:
    target=pathlib.Path(tmp)/"grafito-vulkan-lab"
    shutil.copyfile(source,target);target.chmod(0o700)
    env=dict(os.environ)
    for k in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE"):
        env.pop(k,None)
    out=pathlib.Path(tempfile.mkdtemp(prefix="grafito-vulkan-",dir=pathlib.Path.home()))
    log=out/"informe.txt"
    print(f"Informe: {log}",flush=True)
    with log.open("wb") as f:
        result=subprocess.run([str(target),"--smoke","--require-gpu"],env=env,stdout=f,stderr=subprocess.STDOUT,timeout=40)
    text=log.read_text(errors="replace");print(text)
    if result.returncode or "VULKAN_SMOKE_PASS" not in text or "hardware=true" not in text:
        raise SystemExit("RESULTADO=FAIL")
    print("RESULTADO=PASS")
