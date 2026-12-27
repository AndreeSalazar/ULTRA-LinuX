#!/usr/bin/env python3
"""Roundtrip 7z/ZIP/TAR using the exact UPKG's Linux console program."""
import hashlib, pathlib, subprocess, tempfile, zipfile, sys
stage=pathlib.Path(sys.argv[1] if len(sys.argv)>1 else "/tmp/ultra-7zip-stage")
binary=stage/"usr/bin/7zz"
def run(*a,cwd=None,ok=True):
 r=subprocess.run([str(binary),*map(str,a)],cwd=cwd,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=40)
 if ok and r.returncode:raise RuntimeError(r.stdout.decode(errors="replace"))
 if not ok and not r.returncode:raise RuntimeError("bad archive accepted")
 return r.stdout
with tempfile.TemporaryDirectory(prefix="ultra-archive-test-") as t:
 root=pathlib.Path(t);original=root/"origen";original.mkdir()
 files={"texto español.txt":"Perú: emoji 😀\n".encode(),"datos.bin":bytes(range(256))*4096,"carpeta/sub.txt":b"ULTRA\n"}
 for name,data in files.items():
  p=original/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data)
 for fmt in ("7z","zip","tar"):
  arc=root/("archivo."+fmt)
  run("a","-t"+fmt,"-mmt=2",arc,".",cwd=original)
  run("t",arc)
  dest=root/("extraido-"+fmt);dest.mkdir()
  run("x","-aos","-o"+str(dest),arc)
  for name,data in files.items():assert (dest/name).read_bytes()==data,(fmt,name)
  print("ARCHIVE_ROUNDTRIP_PASS",fmt,arc.stat().st_size,flush=True)
  if fmt=="7z":
   damaged=root/"damaged.7z";damaged.write_bytes(arc.read_bytes()[:32])
   run("t",damaged,ok=False);print("CORRUPTION_REJECT_PASS",flush=True)
 # Explicit traversal fixture inside the isolated temporary directory.
 sentinel=root/"escape.txt";sentinel.write_bytes(b"original")
 attack=root/"traversal.zip"
 with zipfile.ZipFile(attack,"w") as z:z.writestr("../escape.txt",b"tampered");z.writestr("/tmp/ultra-absolute-test.txt",b"bad")
 dest=root/"sandbox";dest.mkdir()
 subprocess.run(
 [str(binary),"x","-aos","-o"+str(dest),str(attack)],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=20)
 assert sentinel.read_bytes()==b"original" and not pathlib.Path("/tmp/ultra-absolute-test.txt").exists()
 print("TRAVERSAL_FIXTURE_PASS",flush=True)
 # Existing destination is kept with skip-existing.
 dest=root/"extraido-zip";p=dest/"texto español.txt";p.write_bytes(b"existing")
 run("x","-aos","-o"+str(dest),root/"archivo.zip")
 assert p.read_bytes()==b"existing"
 print("NO_OVERWRITE_PASS",flush=True)
print("ULTRA_7ZIP_STAGE_PASS")
