#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Install exclusively the verified ULTRA TUBO 0.4 candidate."""
import argparse,json,os,shutil,subprocess,time
from pathlib import Path
from instalar_e_dual_056 import ACTIVE, BUILD, DAILY, KERNEL, check, copy_safe, sha

BASE='3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d'
CANDIDATE='aa0363263001c7370c1fbab8e51880da7bebfd6632f358e85e1bdd2c14cf1612'
STABLE='8af2e4d78596213b386be79b322b3d4e4a11bed3fa4b5570778a8a81abb5bde4'

def require(ok, reason):
    if not ok: raise RuntimeError(reason)

def health():
    command=("$ErrorActionPreference='Stop'; $v=Get-Volume -DriveLetter A; "
             "if($v.FileSystemLabel -ne 'BMO-X2' -or $v.FileSystem -ne 'FAT32' -or "
             "$v.HealthStatus -ne 'Healthy' -or ($v.OperationalStatus -join ',') -ne 'OK'){exit 2}; "
             "$v.UniqueId")
    uid=subprocess.check_output(['powershell.exe','-NoProfile','-NonInteractive','-Command',command],
                                text=True,timeout=30).strip()
    require(uid,'Missing volume identity')
    return uid

def main():
    p=argparse.ArgumentParser();p.add_argument('--apply',action='store_true');args=p.parse_args()
    out=BUILD/'tubo-cooperacion-20261228-035824'
    source=out/'sistema-pc.erofs'
    # The exact current EROFS already exists as a verified C: artifact.
    # Reuse it as the recovery copy rather than duplicate three gigabytes.
    backup=BUILD/'ultra-tubo-persistencia-20261227-121652/sistema-pc.erofs'
    meta=json.loads((out/'imagen.json').read_text(encoding='utf8'))
    require((meta['base'],meta['sha256'],meta['bytes'])==(BASE,CANDIDATE,2960871424),'candidate metadata mismatch')
    require(meta['payload']=={'usr/local/bin/ultra-io-perfil':'8f6141041ac5b30d702b4d820f03c0584e1d1314a91c706b18a0acbdbc79edb8','usr/local/libexec/ultra-preparar-limites':'aa79f38902bc2081b4bba00c9106b7e50859885fb5a472fe191a4adf40e13211'},'unexpected payload')
    proof=(out/'report-boot.txt').read_text(encoding='utf8')
    require('TUBO_COOPERACION_BOOT_PASS' in proof,'missing boot proof')
    pack=(out/'serial.log').read_text(encoding='utf8',errors='replace')
    require('ULTRA_E_FULL_COMPARE_PASS unchanged_entries=168914' in pack and 'allowed=2' in pack,'missing comparison proof')
    check(source,CANDIDATE);check(backup,BASE)
    require(source.stat().st_size==meta['bytes']<2**32,'invalid size')
    uid=health()
    root=Path('A:/ULTRA');boot=Path('A:/EFI/ULTRA')
    active=root/ACTIVE
    stable=root/(ACTIVE+'.respaldo-E-050-20261226-101711')
    daily=root/'GRAFITO/daily.sh'
    protected=(boot/'ULTRA-PC.EFI',boot/'ULTRA.EFI',daily,stable,root/'datos.ext4',
               root/'sistema-7.3.0-rc7-g32c52ec87d62.erofs')
    for f in (*protected,active):
        require(f.resolve(strict=True)==f and f.is_file(),f'Unexpected target {f}')
    check(active,BASE)
    before={f:sha(f) for f in protected}
    require((before[stable],before[daily],before[protected[0]])==(STABLE,DAILY,KERNEL),'stable or kernel mismatch')
    require(shutil.disk_usage(root).free>meta['bytes']+backup.stat().st_size+64*1024**2,'insufficient staging/recovery space')
    require(health()==uid,'volume changed')
    print('TUBO_PREFLIGHT_PASS; backup C exact; A healthy; protected files confirmed',flush=True)
    if not args.apply:return
    stamp=str(time.time_ns())
    pending=root/(ACTIVE+'.tubo-cooperacion-pendiente-'+stamp)
    swapped=False
    try:
        copy_safe(source,pending,CANDIDATE)
        print('TUBO_STAGE_SHA_PASS',flush=True)
        require(health()==uid,'volume changed after staging')
        check(active,BASE)
        os.replace(pending,active);swapped=True
        check(active,CANDIDATE)
        for f,digest in before.items():check(f,digest)
        require(health()==uid,'health after swap')
    except Exception:
        if swapped:
            require(health()==uid,'cannot safely restore on different/unhealthy volume')
            restore=root/(ACTIVE+'.restaurar-tubo-cooperacion-'+stamp)
            copy_safe(backup,restore,BASE)
            os.replace(restore,active);check(active,BASE)
            print('TUBO_ROLLBACK_SHA_PASS',flush=True)
        raise
    evidence=dict(stable='0.50',experimental='0.57',sha256=CANDIDATE,
                  backup_c=str(backup),backup_sha256=BASE,health='Healthy/OK',
                  protected_sha256={f.name:digest for f,digest in before.items()},
                  tubo_default_unchanged=True,installed_at=time.strftime('%Y-%m-%dT%H:%M:%S'))
    (out/'installation.json').write_text(json.dumps(evidence,indent=2)+'\n',encoding='utf8')
    print('TUBO_COOPERACION_INSTALL_PASS',CANDIDATE,flush=True)

if __name__=='__main__':main()
