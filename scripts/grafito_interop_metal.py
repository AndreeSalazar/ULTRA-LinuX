#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Grafito: consult Vulkan DMA-BUF and DRM primary-plane formats without modesetting."""
import hashlib
import os
import pathlib
import platform
import re
import shutil
import stat
import subprocess
import sys
import tempfile

BINARIES = {"grafito-interop-vulkan": "1aea132444e57bfe4915d6af600bdfae1b13ca536208f3c36421dda1b2f78992",
            "grafito-interop-kms": "3ce4b93dc08f76939beb9b23fa1d543ff167b52127a8c85b41ae080d7fd90ef4"}
VK = re.compile(r"^VULKAN_MODIFIER fourcc=(XR24|XB24) modifier=(0x[0-9a-f]{16}) planes=1 dedicated=(true|false) max=(\d+)x(\d+)$", re.M)
KMS = re.compile(r"^KMS_MODIFIER plane=(\d+) crtc=(\d+) fourcc=(XR24|XB24) modifier=(0x[0-9a-f]{16}) mode=(\d+)x(\d+)$", re.M)
def intersect(vk, kms):
    caps = {}
    for f, m, d, w, h in VK.findall(vk):
        key = (f, m)
        value = (d, int(w), int(h))
        if key in caps and caps[key] != value:
            raise ValueError("ambiguous Vulkan modifier")
        caps[key] = value
    result = set()
    for plane, crtc, f, m, w, h in KMS.findall(kms):
        v = caps.get((f, m))
        if v and 0 < int(w) <= v[1] and 0 < int(h) <= v[2]:
            result.add((int(plane),int(crtc),f,m,v[0],int(w),int(h)))
    return sorted(result)

def identity(vk):
    prim = re.findall(r"^INTEROP_PRIMARY (\d+:\d+)$", vk, re.M)
    pci = re.findall(r"^INTEROP_PCI ([0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\.[0-7])$", vk, re.M)
    if len(prim)>1 or len(pci)>1 or not (prim or pci):
        raise ValueError("Vulkan GPU identity missing or ambiguous")
    return prim[0] if prim else None, pci[0] if pci else None

def choose_card(vk, cards):
    prim,pci=identity(vk)
    good=[name for name, node, bdf in cards if (prim is None or prim==node) and (pci is None or pci==bdf)]
    if len(good)!=1:
        raise ValueError("no unique DRM card matching Vulkan device")
    return good[0]

def self_test():
    v="INTEROP_PRIMARY 226:0\nINTEROP_PCI 0000:29:00.0\nVULKAN_MODIFIER fourcc=XR24 modifier=0x0000000000000000 planes=1 dedicated=true max=4096x2160\n"
    k="KMS_MODIFIER plane=41 crtc=12 fourcc=XR24 modifier=0x0000000000000000 mode=1920x1080\n"
    assert intersect(v,k)==[(41,12,"XR24","0x0000000000000000","true",1920,1080)]
    assert not intersect(v,k.replace("XR24","XB24"))
    assert not intersect(v,k.replace("1920x1080","7680x4320"))
    assert not intersect(v,k.replace("0000000000000000","0000000000000001"))
    cards=[("/dev/dri/card0","226:0","0000:29:00.0"),("/dev/dri/card1","226:1","0000:2a:00.0")]
    assert choose_card(v,cards)==cards[0][0]
    try:
        choose_card(v.replace("226:0","226:1"),cards)
    except ValueError:
        pass
    else:
        raise AssertionError("conflicting identity accepted")
    print("INTEROP_POLICY_PASS six checks")

def main():
    if sys.argv[1:]==["--self-test"]:
        self_test()
        return
    if len(sys.argv)!=1:
        raise SystemExit("Uso: python interop.py")
    if platform.system()!="Linux" or os.geteuid()==0:
        raise SystemExit("Ejecutar en ULTRA como usuario normal, sin sudo")
    root=pathlib.Path(__file__).resolve().parent
    srcs={name:root/name for name in BINARIES}
    for name,source in srcs.items():
        if hashlib.sha256(source.read_bytes()).hexdigest()!=BINARIES[name]:
            raise SystemExit(f"SHA256 incorrecto: {name}")
    env=dict(os.environ)
    for key in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE","VK_LAYER_PATH","VK_ADD_LAYER_PATH"):
        env.pop(key,None)
    out=pathlib.Path(tempfile.mkdtemp(prefix="grafito-interop-",dir=pathlib.Path.home()))
    log=out/"informe.txt"
    print(f"Informe: {log}",flush=True)
    with tempfile.TemporaryDirectory(prefix="grafito-interop-",dir="/tmp") as tmp:
        for name,source in srcs.items():
            target=pathlib.Path(tmp)/name
            shutil.copyfile(source,target);target.chmod(0o700)
        def run(name,*args):
            p=subprocess.run([str(pathlib.Path(tmp)/name),*args],cwd=out,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors="replace",timeout=30)
            with log.open("a",encoding="utf-8") as f:
                f.write(p.stdout)
            print(p.stdout,flush=True)
            if p.returncode:raise ValueError(f"{name}: diagnóstico no disponible (exit={p.returncode})")
            return p.stdout
        try:
            vk=run("grafito-interop-vulkan","--interop-probe","--require-gpu")
            cards=[]
            for d in sorted(pathlib.Path("/dev/dri").glob("card*")):
                if not re.fullmatch(r"card\d+",d.name):continue
                st=d.lstat()
                if not stat.S_ISCHR(st.st_mode):continue
                sysdev=pathlib.Path("/sys/class/drm")/d.name/"device"
                bdf=sysdev.resolve(strict=True).name if sysdev.exists() else ""
                cards.append((str(d),f"{os.major(st.st_rdev)}:{os.minor(st.st_rdev)}",bdf))
            card=choose_card(vk,cards)
            kms=run("grafito-interop-kms","--format-modifiers",card)
            common=intersect(vk,kms)
            if not common:raise ValueError("no exact common format/modifier for actual plane geometry")
            for plane,crtc,f,m,d,w,h in common:
                line=f"CANDIDATO plane={plane} crtc={crtc} fourcc={f} modifier={m} dedicated={d} mode={w}x{h}"
                print(line)
                with log.open("a",encoding="utf-8") as l:l.write(line+"\n")
            result=f"RESULTADO=CANDIDATOS ({len(common)}); sin importar buffers ni presentar"
            print(result)
            with log.open("a",encoding="utf-8") as l:l.write(result+"\n")
        except (OSError,ValueError,subprocess.TimeoutExpired) as e:
            reason=f"RESULTADO=NO_VERIFICADO: {e}"
            print(reason)
            with log.open("a",encoding="utf-8") as l:l.write(reason+"\n")
            raise SystemExit(1)
if __name__=="__main__":
    main()
