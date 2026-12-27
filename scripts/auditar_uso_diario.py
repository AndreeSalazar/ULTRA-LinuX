#!/usr/bin/env python3
"""Compare selected Ubuntu desktop functions with ULTRA's pinned package snapshot."""
import argparse,csv,hashlib,json,pathlib
ROOT=pathlib.Path(__file__).resolve().parents[1]
SNAP=ROOT/"evidencias/ultra-pkg-2026-12-26/inventario.tsv"
MATRIX=ROOT/"config/perfiles-uso-diario.tsv"
PIN="c17513db3cb82e09968bce5c5690fa26c6458f63f69a1d4b513c9b933fa50bda"
def audit(snapshot, matrix, index):
 raw=snapshot.read_bytes()
 if hashlib.sha256(raw).hexdigest()!=PIN:raise ValueError("snapshot pin mismatch")
 packages={p[1]:p[2] for line in raw.decode("utf8").splitlines() if (p:=line.split("\t"))[0]=="PACKAGE"}
 if len(packages)!=582:raise ValueError("unexpected snapshot count")
 candidates={}
 if index:
  data=json.loads(index.read_text(encoding="utf8"))
  candidates={p["name"]:p["version"] for p in data["packages"]}
 def split(s):return [] if s=="-" else s.split(",")
 rows=[]
 with matrix.open(encoding="utf-8-sig",newline="") as f:
  for r in csv.DictReader(f,delimiter="\t"):
   want=split(r["ultra_paquetes_snapshot"]);proposed=split(r["upkg_candidato"])
   source=r["ultra_fuente_proyecto"]
   rows.append(dict(area=r["area"],ubuntu_referencia=r["ubuntu_referencia"],perfil=r["perfil"],
     presentes_snapshot={n:packages[n] for n in want if n in packages},
     ausentes_snapshot=[n for n in want if n not in packages],
     fuente_local=source if source!="-" and (ROOT/source).is_file() else None,
     candidatos_index={n:candidates[n] for n in proposed if n in candidates},
     candidatos_pendientes=[n for n in proposed if n not in candidates],
     decision=r["decision"]))
 if len(rows)!=len({r["area"] for r in rows}):raise ValueError("duplicate area")
 return dict(snapshot_sha256=PIN,snapshot_package_count=len(packages),scope="inventory and source; index listing not signature verification; no install",areas=rows)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument("--index",type=pathlib.Path);a=p.parse_args()
 print(json.dumps(audit(SNAP,MATRIX,a.index),indent=2,ensure_ascii=True))
if __name__=="__main__":main()
