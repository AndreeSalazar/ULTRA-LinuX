#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Replace only the validated 0.56 PC image on BMO-X2. Dry run by default."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

from instalar_e_dual_056 import ACTIVE, BUILD, DAILY, KERNEL, check, copy_safe, sha
from preparar_grafito_057 import BASE

STABLE = "8af2e4d78596213b386be79b322b3d4e4a11bed3fa4b5570778a8a81abb5bde4"
PAYLOAD = "e72cc87d18de06f360d55299c0b476e40b2981df8e7ca5441287300567a929c3"
CANDIDATE = "289bf54e267721e5e7c902b7ec4f87430869fb4516b5cd0fe4c2764c3ad97df9"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def health():
    command = (
        "$ErrorActionPreference='Stop'; $v=Get-Volume -DriveLetter A; "
        "if($v.FileSystemLabel -ne 'BMO-X2' -or $v.FileSystem -ne 'FAT32' -or "
        "$v.HealthStatus -ne 'Healthy' -or ($v.OperationalStatus -join ',') -ne 'OK'){exit 2}; "
        "$v.UniqueId"
    )
    uid = subprocess.check_output(["powershell.exe", "-NoProfile", "-NonInteractive",
                                   "-Command", command], text=True, timeout=30).strip()
    require(uid, "Missing volume identity")
    return uid


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--apply", action="store_true")
    apply = parser.parse_args().apply
    out = BUILD / "ultra-e-menu-057-20261227-110459"
    meta = json.loads((out / "imagen.json").read_text(encoding="utf8"))
    require((meta["base"], meta["efi"], meta["sha256"], meta["payload_sha256"]) ==
            (BASE, KERNEL, CANDIDATE, PAYLOAD), "Unexpected build")
    proof = (out / "report-boot.txt").read_text(encoding="utf8")
    for marker in ("ULTRA_E_DUAL_BOOT_057_PASS", "ULTRA_E_FULL_COMPARE_PASS", "KMS_INSPECT_OK"):
        require(marker in proof, marker)
    require("GRAFITO_MENU_POWER_EXIT_PASS" in (out / "report.txt").read_text(encoding="utf8"),
            "Power exit test missing")
    source = out / "sistema-pc.erofs"
    backup = BUILD / "ultra-e-menu-20261227-045233/sistema-pc.erofs"
    check(source, CANDIDATE)
    check(backup, BASE)
    require(source.stat().st_size == meta["bytes"] < 2**32, "Image size mismatch")
    uid = health()
    root = Path("A:/ULTRA")
    boot = Path("A:/EFI/ULTRA")
    active = root / ACTIVE
    stable = root / (ACTIVE + ".respaldo-E-050-20261226-101711")
    daily = root / "GRAFITO/daily.sh"
    protected = (boot / "ULTRA-PC.EFI", boot / "ULTRA.EFI", daily, stable, root / "datos.ext4",
                 root / "sistema-7.3.0-rc7-g32c52ec87d62.erofs")
    for path in (*protected, active):
        require(path.resolve(strict=True) == path, f"Unexpected target {path}")
    check(active, BASE)
    before = {p: sha(p) for p in protected}
    require((before[stable], before[daily], before[protected[0]]) == (STABLE, DAILY, KERNEL),
            "Stable or boot image differs")
    require(shutil.disk_usage(root).free > meta["bytes"] + backup.stat().st_size + 64 * 1024**2,
            "Staging and recovery space unavailable")
    require(health() == uid, "Volume changed")
    print("GRAFITO_057_PREFLIGHT_PASS backup=0.56 stable=0.50 health=OK", flush=True)
    if not apply:
        return
    pending = root / (ACTIVE + ".057-pendiente-" + str(time.time_ns()))
    copy_safe(source, pending, CANDIDATE)
    print("GRAFITO_057_STAGED_SHA_PASS", flush=True)
    require(health() == uid, "Volume changed after staging")
    check(active, BASE)
    os.replace(pending, active)
    try:
        check(active, CANDIDATE)
        for path, digest in before.items():
            check(path, digest)
        require(health() == uid, "Verify drive health")
    except Exception:
        if health() == uid and (not active.exists() or sha(active) != BASE):
            restore = root / (ACTIVE + ".recuperar-" + str(time.time_ns()))
            copy_safe(backup, restore, BASE)
            os.replace(restore, active)
            check(active, BASE)
        raise
    evidence = dict(stable="0.50", experimental="0.57", sha256=CANDIDATE, backup_056_sha256=BASE,
                    health="Healthy/OK", protected_sha256={p.name: digest for p, digest in before.items()})
    (out / "installation.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf8")
    print("GRAFITO_057_INSTALL_PASS", CANDIDATE)


if __name__ == "__main__":
    main()
