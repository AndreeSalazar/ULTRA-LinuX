#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Install verified 0.50 EROFS and daily script together; never change EFI/data."""
import argparse, hashlib, json, os, pathlib, shutil, subprocess, sys, time
ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/"build").resolve()
BASE="10be7d771c1b7f940cbbf425889deb192b14534575837e97ca7ab7e413b964cd"
KERNEL="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
ACTIVE="sistema-7.3.0-rc7-pc-g32c52ec87d62.erofs"
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def require(p,h):
    if sha(p)!=h: raise RuntimeError(f"unexpected sha: {p}")
def copy_safe(source, dest, digest):
    if dest.exists(): raise RuntimeError(f"target exists: {dest}")
    with source.open("rb") as r,dest.open("xb") as w:
        shutil.copyfileobj(r,w,4*1024**2)
        w.flush();os.fsync(w.fileno())
    require(dest,digest)
def main():
    p=argparse.ArgumentParser()
    p.add_argument("candidate");p.add_argument("--apply",action="store_true")
    a=p.parse_args()
    out=(ROOT/a.candidate).resolve(strict=True)
    assert out.is_relative_to(BUILD) and out.name.startswith("ultra-e-menu-")
    meta=json.loads((out/"imagen.json").read_text(encoding="utf8"))
    proof=(out/"report-boot.txt").read_text(encoding="utf8")
    assert "ULTRA_E_BOOT_050_PASS" in proof and "ULTRA_E_FULL_COMPARE_PASS" in proof
    assert meta["base"]==BASE and meta["efi"]==KERNEL
    source=out/"sistema-pc.erofs";require(source,meta["sha256"])
    assert source.stat().st_size==meta["bytes"]<2**32
    stage=BUILD/"grafito-050"
    manifest=json.loads((stage/"profile-050-sha256.json").read_text(encoding="utf8"))
    checks=json.loads((out/"payload-sha256.json").read_text(encoding="utf8"))
    assert checks["usr/local/libexec/grafito/grafito-kms-lab"]==manifest["grafito-kms-050"]
    target=pathlib.Path("A:/ULTRA").resolve(strict=True)
    assert str(target).lower() in ("a:\\ultra","a:/ultra")
    active=target/ACTIVE;require(active,BASE)
    boot=pathlib.Path("A:/EFI/ULTRA").resolve(strict=True)
    require(boot/"ULTRA-PC.EFI",KERNEL)
    before={str(x):sha(x) for x in (boot/"ULTRA-PC.EFI",boot/"ULTRA.EFI",target/"datos.ext4",target/"sistema-7.3.0-rc7-g32c52ec87d62.erofs")}
    daily=target/"GRAFITO/daily.sh"
    old_daily=sha(daily)
    prev=json.loads((BUILD/"grafito-049/profile-049-sha256.json").read_text(encoding="utf8"))
    assert old_daily==prev["daily-049.sh"]
    required=source.stat().st_size+active.stat().st_size+sum((stage/n).stat().st_size for n in manifest)+64*1024**2
    assert shutil.disk_usage(target).free>required,"insufficient backup+stage free space"
    print("ULTRA_E_050_PREFLIGHT_PASS",meta["sha256"],"backup+stage capacity confirmed",flush=True)
    if not a.apply:return
    subprocess.run([sys.executable,str(ROOT/"scripts/preparar_grafito_050.py"),"--install"],check=True,cwd=ROOT)
    stamp=time.strftime("%Y%m%d-%H%M%S")
    backup=target/(ACTIVE+".respaldo-E-049-"+stamp)
    pending=target/(ACTIVE+".050-pendiente-"+stamp)
    # Current active remains intact until both durable verified copies exist.
    copy_safe(active,backup,BASE)
    copy_safe(source,pending,meta["sha256"])
    require(active,BASE);require(daily,old_daily)
    try:
        os.replace(pending,active)
        require(active,meta["sha256"])
        subprocess.run([sys.executable,str(ROOT/"scripts/preparar_grafito_050.py"),"--install","--activate"],check=True,cwd=ROOT)
        require(daily,manifest["daily-050.sh"])
        for name,digest in before.items():require(pathlib.Path(name),digest)
    except Exception:
        # Restore only the previous verified ULTRA root and launcher, never EFI.
        restore=target/(ACTIVE+".restaurar-"+stamp)
        copy_safe(backup,restore,BASE);os.replace(restore,active);require(active,BASE)
        if sha(daily)!=old_daily:
            original=target/"GRAFITO/daily-049.sh"
            temp=target/("GRAFITO/daily-049-restaurar-"+stamp)
            copy_safe(original,temp,old_daily);os.replace(temp,daily);require(daily,old_daily)
        raise
    result={"active":str(active),"sha256":meta["sha256"],"backup":str(backup),"backup_sha256":BASE,
            "daily_sha256":manifest["daily-050.sh"],"grafito_elf":manifest["grafito-kms-050"],
            "efi_datos_generic_unchanged":True,"boot_proof":"ULTRA_E_BOOT_050_PASS"}
    (out/"installation.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf8")
    print("ULTRA_E_050_INSTALL_PASS",json.dumps(result),flush=True)
if __name__=="__main__":main()
