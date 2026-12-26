
import os,stat,hashlib,json
from pathlib import Path
old=Path("/tmp/oldsys");new=Path("/tmp/newsys")
allowed=set(json.loads(Path("/tmp/menu-payload-sha256.json").read_text()))
if any(n.startswith("usr/local/libexec/grafito/fonts/") for n in allowed):
 allowed.add("usr/local/libexec/grafito/fonts")
if any(n.startswith("usr/local/libexec/grafito-experimental/") for n in allowed):
 allowed.update({"usr/local/libexec/grafito-experimental","usr/local/libexec/grafito-experimental/fonts"})
def paths(root):
 result=set()
 for a,dirs,files in os.walk(root,followlinks=False):
  for n in dirs+files:result.add((Path(a)/n).relative_to(root).as_posix())
 return result
op=paths(old);np=paths(new)
assert not ((op^np)-allowed),sorted((op^np)-allowed)[:30]
oc={};nc={};links={};rev={};count=0;bytes_checked=0
def digest(p,st,cache):
 key=(st.st_dev,st.st_ino)
 if key not in cache:
  with p.open("rb") as f:cache[key]=hashlib.file_digest(f,"sha256").hexdigest()
 return cache[key]
def xattrs(p):
 return {n:os.getxattr(p,n,follow_symlinks=False) for n in os.listxattr(p,follow_symlinks=False)}
for rel in sorted((op&np)-allowed):
 a=old/rel;b=new/rel;sa=a.lstat();sb=b.lstat()
 assert (sa.st_mode,sa.st_uid,sa.st_gid,sa.st_rdev)==(sb.st_mode,sb.st_uid,sb.st_gid,sb.st_rdev),("metadata",rel)
 assert xattrs(a)==xattrs(b),("xattrs",rel)
 if stat.S_ISLNK(sa.st_mode):assert os.readlink(a)==os.readlink(b),("symlink",rel)
 elif stat.S_ISREG(sa.st_mode):
  assert sa.st_size==sb.st_size and digest(a,sa,oc)==digest(b,sb,nc),("content",rel)
  assert links.setdefault(sa.st_ino,sb.st_ino)==sb.st_ino and rev.setdefault(sb.st_ino,sa.st_ino)==sa.st_ino,("hardlink",rel)
  bytes_checked+=sa.st_size
 count+=1
print(f"ULTRA_E_FULL_COMPARE_PASS unchanged_entries={count} regular_bytes={bytes_checked} allowed={len(allowed)}")
