#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Install the verified dual-channel E menu, retaining stable 0.50 and backups."""
import argparse,hashlib,json,os,pathlib,shutil,time
ROOT=pathlib.Path(__file__).resolve().parents[1]; BUILD=(ROOT/"build").resolve()
BASE="3ea56c0cb5f7deb614ecc0d19e3daa367d7e57b76aaaff7e9b24534a280277f4"
KERNEL="11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12"
ACTIVE="sistema-7.3.0-rc7-pc-g32c52ec87d62.erofs"
DAILY="8e337c183e2550a6f6f304e8120dc74b9935e774d9ab581bfb29682921972d80"
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def check(p,h):
    if sha(p)!=h:raise RuntimeError(f"unexpected SHA: {p}")
def copy_safe(src,dst,digest):
    with src.open("rb") as r,dst.open("xb") as w:
        shutil.copyfileobj(r,w,4*1024**2);w.flush();os.fsync(w.fileno())
    check(dst,digest)
def main():
    p=argparse.ArgumentParser();p.add_argument("candidate");p.add_argument("--apply",action="store_true");a=p.parse_args()
    out=(ROOT/a.candidate).resolve(strict=True);assert out.is_relative_to(BUILD) and out.name.startswith("ultra-e-menu-")
    meta=json.loads((out/"imagen.json").read_text(encoding="utf8"))
    proof=(out/"report-boot.txt").read_text(encoding="utf8")
    assert "ULTRA_E_DUAL_BOOT_056_PASS" in proof and "ULTRA_E_FULL_COMPARE_PASS" in proof
    assert meta["base"]==BASE and meta["efi"]==KERNEL
    source=out/"sistema-pc.erofs";check(source,meta["sha256"])
    assert source.stat().st_size==meta["bytes"]<2**32
    original=BUILD/"ultra-e-menu-20261226-142048/sistema-pc.erofs";check(original,BASE)
    checks=json.loads((out/"payload-sha256.json").read_text())
    prefix="usr/local/libexec/grafito-experimental/"
    assets=BUILD/"grafito-056/lote-p-assets"
    assetmeta=json.loads((assets/"manifest.json").read_text(encoding="utf8"))["files"]
    assert len(assetmeta)==23
    assert set(checks)=={prefix+"grafito-kms-lab",prefix+"seat-supervisor.sh",prefix+"version","usr/local/libexec/ultra-menu"}|set(assetmeta)
    binary_sha="46f7fbe7489963c5f543a03c5333c77820d9d4f3c8a0cc4fe158cdafb0627894"
    assert checks[prefix+"grafito-kms-lab"]==binary_sha
    check(BUILD/"grafito-056/lote-p/grafito-kms-lab",binary_sha)
    supervisor=out/"seat-supervisor-056.sh"
    check(supervisor,checks[prefix+"seat-supervisor.sh"])
    assert binary_sha in supervisor.read_text(encoding="utf8") and "GRAFITO KMS 0.56" in supervisor.read_text(encoding="utf8") and b"\r\n" not in supervisor.read_bytes()
    assert checks[prefix+"version"]==hashlib.sha256(b"0.56\n").hexdigest()
    menu=ROOT/"src/rootfs/bin/ultra-menu";check(menu,checks["usr/local/libexec/ultra-menu"]);assert b"\r\n" not in menu.read_bytes()
    for name,desc in assetmeta.items():
        assert checks[name]==desc["sha256"];check(assets/"payload"/name,desc["sha256"])
    target=pathlib.Path("A:/ULTRA").resolve(strict=True)
    assert target.as_posix().lower()=="a:/ultra"
    active=target/ACTIVE;check(active,BASE)
    boot=pathlib.Path("A:/EFI/ULTRA").resolve(strict=True);check(boot/"ULTRA-PC.EFI",KERNEL)
    daily=target/"GRAFITO/daily.sh";check(daily,DAILY)
    stable_backup=target/(ACTIVE+".respaldo-E-050-20261226-101711")
    check(stable_backup,"8af2e4d78596213b386be79b322b3d4e4a11bed3fa4b5570778a8a81abb5bde4")
    required=source.stat().st_size+64*1024**2
    assert shutil.disk_usage(target).free>required,"insufficient backup+staging space"
    print("ULTRA_E_DUAL_PREFLIGHT_PASS; stable daily/EFI/experimental hashes verified; backup on C verified",meta["sha256"],flush=True)
    if not a.apply:return
    protected=(boot/"ULTRA-PC.EFI",boot/"ULTRA.EFI",target/"datos.ext4",target/"sistema-7.3.0-rc7-g32c52ec87d62.erofs")
    before={str(f):sha(f) for f in protected}
    stamp=time.strftime("%Y%m%d-%H%M%S")
    pending=target/(ACTIVE+".dual-056-pendiente-"+stamp)
    check(original,BASE);print("RESPALDO_DUAL_C_VERIFICADO",original,flush=True)
    copy_safe(source,pending,meta["sha256"]);print("NUEVA_IMAGEN_VERIFICADA",flush=True)
    check(active,BASE);check(daily,DAILY)
    try:
        os.replace(pending,active);check(active,meta["sha256"]);check(daily,DAILY)
        for name,digest in before.items():check(pathlib.Path(name),digest)
    except Exception:
        restore=target/(ACTIVE+".restaurar-"+stamp);copy_safe(original,restore,BASE)
        os.replace(restore,active);check(active,BASE);raise
    result={"sha256":meta["sha256"],"stable_backup_a":str(stable_backup),"stable_backup_sha256":"8af2e4d78596213b386be79b322b3d4e4a11bed3fa4b5570778a8a81abb5bde4","backup_c":str(original),"backup_sha256":BASE,"daily_sha256":DAILY,"stable":"0.50","experimental":"0.56","efi_datos_generic_unchanged":True}
    (out/"installation.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf8")
    print("ULTRA_E_DUAL_056_INSTALL_PASS",json.dumps(result),flush=True)
if __name__=="__main__":main()
