#!/usr/bin/env python3
"""Measure, without altering it, the exact installed immutable image copy."""
import collections,json,os,pathlib,re,stat,sys
root=pathlib.Path(sys.argv[1]).resolve(strict=True)
assert root==pathlib.Path("/tmp/ultra-measure") and (root/"ULTRA-SISTEMA").is_file()
db=root/"var/lib/pacman/local"
owned=set();packages=0;empty_manifests=0
for folder in db.iterdir():
 f=folder/"files"
 if not f.is_file():continue
 packages+=1
 lines=f.read_text(errors="strict").splitlines()
 if '%FILES%' not in lines:
  if any(x.strip() for x in lines):raise ValueError('unexpected nonempty file manifest '+folder.name)
  empty_manifests+=1;continue
 start=lines.index('%FILES%')+1
 for path in lines[start:]:
  if not path or path.startswith("%"):break
  if not path.endswith("/") and not path.startswith("/") and ".." not in pathlib.PurePosixPath(path).parts:owned.add(path)
def is_ultra(path):
 return (path=="ULTRA-SISTEMA" or path.startswith(("etc/ultra/","usr/share/ultra/","usr/local/share/ultra/","usr/share/fonts/ultra-neon/","usr/share/licenses/ultra-neon/"))
   or (path.startswith(("usr/local/bin/","usr/local/libexec/")) and pathlib.PurePosixPath(path).name.startswith(("ultra","grafito","bmo")))
   or (path.startswith("usr/share/applications/") and pathlib.PurePosixPath(path).name.startswith(("ultra-","grafito-"))))
def category(path):
 if path in owned:return "arch_package_owned"
 if is_ultra(path):return "ultra_namespace"
 if path.startswith(("usr/lib/modules/","usr/lib/firmware/","boot/")):return "linux_kernel_modules_firmware"
 if path.startswith("var/lib/pacman/"):return "arch_package_metadata"
 if path.startswith(("opt/","usr/local/")):return "external_or_unclassified_apps"
 return "other_unclassified"
info=collections.defaultdict(lambda:{"files":0,"bytes":0})
sub=collections.defaultdict(lambda:{"files":0,"bytes":0})
seen=set();rootdev=root.stat().st_dev;symlinks=0
for directory,dirs,files in os.walk(root,followlinks=False):
 dirs[:]=[d for d in dirs if not (pathlib.Path(directory)/d).is_symlink()]
 for name in files:
  p=pathlib.Path(directory)/name
  try:s=p.lstat()
  except OSError:raise
  if s.st_dev!=rootdev:raise RuntimeError("unexpected mount")
  if stat.S_ISLNK(s.st_mode):symlinks+=1;continue
  if not stat.S_ISREG(s.st_mode):continue
  # Do not count disk hardlinks multiple times. EROFS directory tree is immutable.
  assert (s.st_dev,s.st_ino) not in seen or s.st_nlink>1
  if (s.st_dev,s.st_ino) in seen:continue
  seen.add((s.st_dev,s.st_ino))
  rel=p.relative_to(root).as_posix()
  group=category(rel);info[group]["files"]+=1;info[group]["bytes"]+=s.st_size
  if group in ("external_or_unclassified_apps","other_unclassified","ultra_namespace"):
   prefix="/".join(rel.split("/")[:3]);sub[(group,prefix)]["files"]+=1;sub[(group,prefix)]["bytes"]+=s.st_size
total=sum(x["bytes"] for x in info.values())
totalfiles=sum(x["files"] for x in info.values())
report={"packages":packages,"empty_manifests":empty_manifests,"regular_unique_files":totalfiles,"symlinks":symlinks,"logical_bytes":total,
 "categories":{k:dict(v,percent_bytes=round(v["bytes"]*100/total,3),percent_files=round(v["files"]*100/totalfiles,3)) for k,v in info.items()},
 "largest_unclassified_groups":[{"class":k[0],"prefix":k[1],**v} for k,v in sorted(sub.items(),key=lambda x:-x[1]["bytes"])[:24]]}
print("ULTRA_OWNERSHIP_JSON_BEGIN")
print(json.dumps(report,ensure_ascii=True))
print("ULTRA_OWNERSHIP_JSON_END")
