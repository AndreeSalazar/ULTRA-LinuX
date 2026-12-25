#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Render the approved Grafito theme on the physical GPU without taking DRM master."""
import argparse, hashlib, os, pathlib, platform, shutil, subprocess, tempfile
p=argparse.ArgumentParser(description=__doc__)
p.add_argument("--mate",action="store_true")
p.add_argument("--movimiento-ms", type=int, choices=range(321), metavar="0..320")
p.add_argument("--reducido",action="store_true")
a=p.parse_args()
if a.reducido and a.movimiento_ms is None:
    p.error("--reducido requiere --movimiento-ms")
if platform.system()!="Linux" or os.geteuid()==0:
    raise SystemExit("Ejecutar en ULTRA como usuario normal, sin sudo")
source=pathlib.Path(__file__).resolve().parent/"grafito-desktop-vulkan"
sha="332432586264bfb641fb9f2823b454812fd63f7338835e31b1bc61246451a097"
if hashlib.sha256(source.read_bytes()).hexdigest()!=sha:
    raise SystemExit("SHA256 del renderizador no coincide")
with tempfile.TemporaryDirectory(prefix="grafito-desktop-",dir="/tmp") as tmp:
    target=pathlib.Path(tmp)/"grafito-desktop-vulkan"
    shutil.copyfile(source,target);target.chmod(0o700)
    env=dict(os.environ)
    for k in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE"):
        env.pop(k,None)
    out=pathlib.Path(tempfile.mkdtemp(prefix="grafito-escritorio-",dir=pathlib.Path.home()))
    log=out/"informe.txt"
    print(f"Informe: {log}",flush=True)
    cmd=[str(target),"--desktop-matte" if a.mate else "--desktop","--require-gpu"]
    if a.movimiento_ms is not None:cmd.append(f"--motion-ms={a.movimiento_ms}")
    if a.reducido:cmd.append("--reduced-motion")
    with log.open("wb") as f:
        result=subprocess.run(cmd,cwd=out,env=env,stdout=f,stderr=subprocess.STDOUT,timeout=45)
    text=log.read_text(errors="replace");print(text)
    capture=out/"grafito-desktop.ppm"
    if result.returncode or "VULKAN_DESKTOP_PASS" not in text or "hardware=true" not in text or not capture.is_file():
        raise SystemExit("RESULTADO=FAIL")
    data=capture.read_bytes()
    header=b"P6\n1280 720\n255\n"
    if not data.startswith(header) or len(data)!=len(header)+1280*720*3:
        raise SystemExit("RESULTADO=FAIL: captura invalida")
    print(f"Captura: {capture}\nSHA256: {hashlib.sha256(data).hexdigest()}\nRESULTADO=PASS")
