#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Install the verified dual-channel E menu, retaining stable 0.50 and backups."""
import argparse,hashlib,json,os,pathlib,shutil,time
ROOT=pathlib.Path(__file__).resolve().parents[1]; BUILD=(ROOT/"build").resolve()
BASE="3340c9ef31102f37ae8ad02c9481cc751c1e69565dc89e62360bca91179a2c3e"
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
    assert "ULTRA_E_DUAL_BOOT_0531_PASS" in proof and "ULTRA_E_FULL_COMPARE_PASS" in proof
    assert meta["base"]==BASE and meta["efi"]==KERNEL
    source=out/"sistema-pc.erofs";check(source,meta["sha256"])
    assert source.stat().st_size==meta["bytes"]<2**32
    original=BUILD/"ultra-e-menu-20261226-112634/sistema-pc.erofs";check(original,BASE)
    checks=json.loads((out/"payload-sha256.json").read_text())
    exp=json.loads((BUILD/"grafito-053-onix/profile-053-sha256.json").read_text())
    assert checks["usr/local/libexec/grafito-experimental/grafito-kms-lab"]==exp["grafito-kms-053"]
    assert checks["usr/local/libexec/grafito-experimental/ultra-sonido"]==exp["ultra-sonido-053"]
    for deployed,staged in {"native-editor.py":"native-editor-053.py","seat-supervisor.sh":"seat-supervisor-053.sh","lumen.rgba":"lumen-053.rgba","marea.rgba":"marea-053.rgba","fonts/NotoColorEmoji.ttf":"NotoColorEmoji-053.ttf","fonts/NotoColorEmoji-LICENSE.txt":"NotoColorEmoji-053-LICENSE.txt"}.items():
        assert checks["usr/local/libexec/grafito-experimental/"+deployed]==exp[staged],deployed
    assert checks["usr/local/libexec/grafito-experimental/version"]==hashlib.sha256(b"0.53.1\n").hexdigest()
    helper=BUILD/"grafito-053-onix/ultra-sonido-053"
    assert sha(helper)==exp["ultra-sonido-053"] and helper.read_bytes().startswith(b"#!/usr/bin/python3\n") and b"\r\n" not in helper.read_bytes()
    assert not any(n.startswith("usr/local/libexec/grafito/") for n in checks)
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
    pending=target/(ACTIVE+".dual-0531-pendiente-"+stamp)
    check(original,BASE);print("RESPALDO_DUAL_C_VERIFICADO",original,flush=True)
    copy_safe(source,pending,meta["sha256"]);print("NUEVA_IMAGEN_VERIFICADA",flush=True)
    check(active,BASE);check(daily,DAILY)
    try:
        os.replace(pending,active);check(active,meta["sha256"]);check(daily,DAILY)
        for name,digest in before.items():check(pathlib.Path(name),digest)
    except Exception:
        restore=target/(ACTIVE+".restaurar-"+stamp);copy_safe(original,restore,BASE)
        os.replace(restore,active);check(active,BASE);raise
    result={"sha256":meta["sha256"],"stable_backup_a":str(stable_backup),"stable_backup_sha256":"8af2e4d78596213b386be79b322b3d4e4a11bed3fa4b5570778a8a81abb5bde4","backup_c":str(original),"backup_sha256":BASE,"daily_sha256":DAILY,"stable":"0.50","experimental":"0.53.1","efi_datos_generic_unchanged":True}
    (out/"installation.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf8")
    print("ULTRA_E_DUAL_0531_INSTALL_PASS",json.dumps(result),flush=True)
if __name__=="__main__":main()
