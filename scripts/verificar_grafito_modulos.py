#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Fail closed on unclassified, duplicate, or missing Grafito files.
Classification is maintained policy, NOT proof of Rust dependency/runtime isolation.
Read-only unless --report explicitly requested. No GPU/DRM or system edits.
"""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path, PurePosixPath
import subprocess
import sys

ROOT=Path(__file__).resolve().parents[1]
MANIFEST=ROOT/'docs/GRAFITO-056-MODULOS.json'
EXPECTED_GROUPS={f'H{i}' for i in range(8)}|{'AUX'}
SCOPE='src/compositor-rust'

def git(*args):
    out=subprocess.check_output(['git','-C',str(ROOT),*args])
    return [s.decode('utf-8') for s in out.split(b'\0') if s]

def errors_for(manifest, entries):
    issues=[]
    counts=Counter()
    if manifest.get('schema')!=1 or manifest.get('scope')!=SCOPE:
        issues.append('schema/scope')
    groups=manifest.get('groups',{})
    if set(groups)!=EXPECTED_GROUPS:issues.append('group roster')
    for owner, group in groups.items():
        if not group.get('authority') or not group.get('gate') or not group.get('name'):
            issues.append(f'missing contract {owner}')
        for path, role in group.get('files',[]):
            p=PurePosixPath(path)
            if p.is_absolute() or '..' in p.parts or '\\' in path or not role:
                issues.append(f'invalid path/role {path}')
            counts[path]+=1
    issues.extend(f'duplicate {p}' for p,n in counts.items() if n!=1)
    issues.extend(f'unclassified {p}' for p in sorted(set(entries)-set(counts)))
    issues.extend(f'manifest absent {p}' for p in sorted(set(counts)-set(entries)))
    return issues

def self_test():
    def m(paths):
        g={x:{'authority':'contract','gate':'gate','name':x,'files':[]} for x in EXPECTED_GROUPS}
        g['H2']['files']=paths
        return {'schema':1,'scope':SCOPE,'groups':g}
    assert errors_for(m([('a.rs','draw')]),['a.rs'])==[]
    assert 'unclassified b.rs' in errors_for(m([('a.rs','draw')]),['a.rs','b.rs'])
    assert 'manifest absent a.rs' in errors_for(m([('a.rs','draw')]),[])
    assert 'duplicate a.rs' in errors_for(m([('a.rs','draw'),('a.rs','draw')]),['a.rs'])
    assert 'invalid path/role ../escape.rs' in errors_for(m([('../escape.rs','draw')]),['../escape.rs'])
    delg=m([('a.rs','draw')]);del delg['groups']['H1']
    assert 'group roster' in errors_for(delg,['a.rs'])
    print('GRAFITO_MAP_SELFTEST_PASS cases=6')

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--report',type=Path,help='Save snapshot of current file SHA, line counts and owners')
    parser.add_argument('--changed-since',help='Show owner for files changed since an explicit commit (not dependency reachability)')
    parser.add_argument('--self-test',action='store_true')
    args=parser.parse_args()
    if args.self_test:self_test()
    manifest=json.loads(MANIFEST.read_text(encoding='utf8'))
    entries=git('ls-files','-z','--cached','--others','--exclude-standard','--',SCOPE)
    paths={p.removeprefix(SCOPE+'/') for p in entries}
    errors=errors_for(manifest,paths)
    if errors:
        for error in errors:print('GRAFITO_MAP_FAIL',error)
        return 1
    by={}
    owner_count={}
    for owner,g in manifest['groups'].items():
        owner_count[owner]=len(g['files'])
        for name, role in g['files']:
            p=ROOT/SCOPE/name
            if not p.is_file():
                print('GRAFITO_MAP_FAIL missing_worktree',name);return 1
            b=p.read_bytes()
            lines=len(b.splitlines()) if p.suffix.lower() in ('.rs','.py','.sh','.wgsl') else None
            by[name]={'owner':owner,'role':role,'sha256':hashlib.sha256(b).hexdigest(),'lines':lines}
    # Existing mixed modules are documented technical debt, never auto-moved.
    long={p:v['lines'] for p,v in by.items() if v['lines'] is not None and v['lines']>1000}
    print(f'GRAFITO_MAP_PASS files={len(by)} groups={len(owner_count)} unclassified=0 duplicates=0')
    for owner,count in owner_count.items():print(f'{owner}: {count} archivos')
    for name,lines in sorted(long.items(),key=lambda x:-x[1]):
        print(f'GRAFITO_MAP_DEBT {name} lines={lines}')
    changed=[]
    if args.changed_since:
        names=git('diff','--name-only','-z',args.changed_since,'--',SCOPE)
        for path in names:
            p=path.removeprefix(SCOPE+'/');v=by.get(p)
            if v:changed.append({'file':p,'owner':v['owner']})
        print('GRAFITO_CHANGED_OWNERS',json.dumps(changed,ensure_ascii=False))
    if args.report:
        payload={'scope':SCOPE,'groups':owner_count,'files':by,'existing_long_files':long,'changed':changed,'note':'Inventory only, not dependency or runtime proof'}
        args.report.write_text(json.dumps(payload,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
    return 0

if __name__=='__main__':sys.exit(main())
