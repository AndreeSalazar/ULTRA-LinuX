#!/usr/bin/env python3
"""Compare real package-database ownership to UPKG metadata, not inferred equivalence."""
import argparse, json, pathlib, re, struct

def ownership(report):
    result={}
    for m in re.finditer(r"ULTRA_OWNED_BEGIN ([a-z0-9+-]+)\n(.*?)ULTRA_OWNED_END \1\n",report.replace("\r",""),re.S):
        name=m[1];paths=m[2].splitlines()
        if name in result or not paths or any(not p.startswith("usr/") or p.endswith("/") for p in paths):
            raise ValueError("invalid ownership block")
        if len(paths)!=len(set(paths)):raise ValueError("duplicate owned path")
        result[name]=set(paths)
    return result
def paths(package):
    with package.open("rb") as f:
        h=f.read(12)
        if len(h)!=12 or h[:8]!=b"UPKG\0\x01\r\n":raise ValueError("bad UPKG")
        n=struct.unpack("<I",h[8:])[0]
        if not 0<n<=1024*1024:raise ValueError("manifest bound")
        m=f.read(n).decode().splitlines()
    name=m[0].split("\t")[1]
    entries={line.split("\t")[4] for line in m[1:]}
    if len(entries)!=len(m)-1:raise ValueError("duplicate paths")
    return name,entries
def impact(inventory):
    result={}
    for row in inventory.splitlines():
        f=row.split("\t")
        if len(f)==5 and f[0]=="DEPENDS":
            for package in f[4].split(","):
                if package:result.setdefault(package,set()).add(f[1])
    return result
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("report",type=pathlib.Path);p.add_argument("inventory",type=pathlib.Path)
    p.add_argument("packages",type=pathlib.Path,nargs="+");a=p.parse_args()
    own=ownership(a.report.read_text(encoding="utf8",errors="replace"))
    used=impact(a.inventory.read_text(encoding="utf8"))
    result={}
    for package in a.packages:
        name,actual=paths(package);old=own.get(name,set())
        missing=old-actual
        result[name]={"owned_original":len(old),"packaged":len(actual),"exact_covered":len(old&actual),
            "missing_exact":sorted(missing),"missing_non_documentation":sorted(x for x in missing if not x.startswith(("usr/share/man/","usr/share/doc/","usr/share/info/","usr/share/locale/"))),
            "missing_runtime_or_devel":sorted(x for x in missing if x.startswith(("usr/bin/","usr/lib/","usr/include/"))),
            "missing_locale_count":sum(x.startswith("usr/share/locale/") for x in missing),
            "missing_doc_count":sum(x.startswith(("usr/share/man/","usr/share/doc/","usr/share/info/")) for x in missing),
            "added":sorted(actual-old),"dependent_packages_by_name_candidates":len(used.get(name,set())),
            "scope":"path comparison only; no ABI guarantee or install"}
    print(json.dumps(result,indent=2,sort_keys=True))
if __name__=="__main__":main()
