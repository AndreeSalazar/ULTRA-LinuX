#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Read-only post-olddefconfig gate for isolated ULTRA SSD kernel candidate."""
import argparse
import json
import re
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
FRAGMENT=ROOT/'config/ssd-laboratorio.config'
DEPENDENCIES={
    'CGROUPS':'y','MEMCG':'y','CGROUP_WRITEBACK':'y','BLOCK':'y',
    'MMU':'y','SYSFS':'y','PROC_FS':'y','MODULES':'y','PSI':'y'
}


def symbols(text):
    result={}
    for line in text.splitlines():
        enabled=re.fullmatch(r'CONFIG_([A-Z0-9_]+)=(.+)',line)
        disabled=re.fullmatch(r'# CONFIG_([A-Z0-9_]+) is not set',line)
        if not enabled and not disabled:continue
        name=enabled[1] if enabled else disabled[1]
        value=enabled[2] if enabled else 'n'
        if name in result:raise ValueError('duplicate CONFIG_'+name)
        result[name]=value
    return result


def audit(fragment,config):
    expected={**DEPENDENCIES,**symbols(fragment)}
    actual=symbols(config)
    result={key:{'expected':value,'actual':actual.get(key)} for key,value in sorted(expected.items())}
    failures=[key for key,row in result.items() if row['actual']!=row['expected']]
    return dict(pass_gate=not failures,checks=result,failures=failures)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('config',type=Path,help='resolved .config after olddefconfig')
    args=parser.parse_args()
    if not args.config.is_file() or args.config.stat().st_size>4*1024**2:
        raise SystemExit('invalid configuration file')
    result=audit(FRAGMENT.read_text(encoding='utf8'),args.config.read_text(encoding='utf8'))
    print(json.dumps(result,indent=2))
    return 0 if result['pass_gate'] else 1


if __name__=='__main__':
    raise SystemExit(main())
