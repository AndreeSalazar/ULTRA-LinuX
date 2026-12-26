"""Build/recheck ULTRA audit work plans via SUPER GRAFO MCP; no source or boot edits."""
from __future__ import annotations
import argparse,csv,json,os,re,subprocess,unicodedata
from collections import Counter,defaultdict
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
AUDIT=ROOT/"docs/auditoria-ultra-2026-12-26"
OUT=ROOT/"docs/planes-super-grafo-2026-12-26"
PREFIX="ultra-20261226-"
DEFAULT=ROOT.parent.parent/"SUPER GRAFO/ultra-carpetas/target/release/ultra-carpetas.exe"

def leer(n):
    with (AUDIT/n).open(encoding="utf8",newline="") as f:
        return list(csv.DictReader(f,delimiter="\t"))

def escribir_tsv(path, lista):
    if not lista: return
    with path.open("w",encoding="utf8",newline="") as f:
        w=csv.DictWriter(f,fieldnames=list(lista[0]),delimiter="\t",lineterminator="\n")
        w.writeheader()
        w.writerows(lista)

def slug(s):
    s=unicodedata.normalize("NFKD",s).encode("ascii","ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+","-",s).strip("-")

class SG:
    def __init__(self,exe):
        env=dict(os.environ)
        if "SUPER_GRAFO_SIN_MEMORIA" in env:
            raise RuntimeError("SUPER_GRAFO_SIN_MEMORIA: persistent plans require SQLite")
        (ROOT/"build/super-grafo-planes").mkdir(parents=True,exist_ok=True)
        self.err=(ROOT/"build/super-grafo-planes/mcp-stderr.log").open("w",encoding="utf8")
        self.p=subprocess.Popen([str(exe),"--mcp",str(ROOT)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=self.err,encoding="utf8",env=env)
        self.i=0
        self.send("initialize",{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"ultra-work-plans","version":"1"}})
        names={x["name"] for x in self.send("tools/list",{})["result"]["tools"]}
        assert {"grupos_listar","grupos_crear","grupos_estado","grupos_marcar"}<=names
    def send(self,m,a):
        self.i+=1
        self.p.stdin.write(json.dumps({"jsonrpc":"2.0","id":self.i,"method":m,"params":a},ensure_ascii=True)+"\n")
        self.p.stdin.flush()
        while True:
            line=self.p.stdout.readline()
            if not line: raise RuntimeError("MCP ended; see mcp-stderr.log")
            r=json.loads(line)
            if r.get("id")==self.i:return r
    def call(self,n,a):
        r=self.send("tools/call",{"name":n,"arguments":a})
        if "error" in r or r["result"].get("isError"):
            raise RuntimeError(str(r.get("error",r.get("result"))))
        return json.loads(r["result"]["content"][0]["text"])
    def paged(self,n,a,field):
        rows=[]
        while True:
            v=self.call(n,{**a,"limite":100,"desde":len(rows)})
            rows.extend(v[field])
            if v.get("siguiente") is None:return v,rows
            if v["siguiente"]!=len(rows):raise RuntimeError("MCP pagination mismatch")
    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=30)
        self.err.close()

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--exe",type=Path,default=DEFAULT)
    ap.add_argument("--refresh",action="store_true",help="recheck saved plans, do not create new plans")
    ap.add_argument("--runtime-only",action="store_true",help="write refresh reports under build/, not baseline docs")
    args=ap.parse_args()
    OUT.mkdir(exist_ok=True)
    target=(ROOT/"build/super-grafo-planes") if args.runtime_only else OUT
    target.mkdir(parents=True,exist_ok=True)
    comps=leer("COMPONENTES.tsv"); contracts=leer("CONTRATOS.tsv"); pk=leer("PAQUETES.tsv"); inventory=leer("INVENTARIO-REPOSITORIO.tsv")
    porcat=defaultdict(list)
    for c in comps:porcat[c["categoria"]].append(c["ruta"])
    # Fix the original roster by category and chunk; no repartition on refresh.
    wanted=[]
    no_indexados=[c for c in comps if Path(c["ruta"]).name==".gitignore"]
    metadata={c["ruta"] for c in no_indexados}
    for cat,rutas in sorted(porcat.items()):
        rutas=sorted(r for r in rutas if r not in metadata)
        for i in range(0,len(rutas),64):
            r=rutas[i:i+64]
            wanted.append({"clave":f"{PREFIX}{slug(cat)}-{i//64+1:02d}","categoria":cat,"rutas":r})
    if args.refresh:
        wanted=json.loads((OUT/"REGISTRO.json").read_text(encoding="utf8"))
    sg=SG(args.exe)
    plans=[]; groups=[]; origins=[]; problems=[]
    try:
        _,existing=sg.paged("grupos_listar",{},"planes")
        existing={r["clave"]:r for r in existing}
        for plan in wanted:
            clave=plan["clave"]
            rutas=plan["rutas"]
            try:
                if clave in existing:
                    if set(existing[clave]["origenes"])!=set(rutas):raise RuntimeError("existing root roster differs")
                elif args.refresh:
                    raise RuntimeError("persistent plan absent; initialize again without --refresh")
                else:
                    sg.call("grupos_crear",{"clave":clave,"rutas":rutas,"profundidad":4,"limite":1})
                v,gs=sg.paged("grupos_estado",{"clave":clave},"grupos")
                assert set(v["origenes"])==set(rutas)
                assert len(gs)==v["grupos_total"]
                assert sum(v["estados"].values())==len(gs)
                plans.append({"clave":clave,"categoria":plan["categoria"],"origenes":len(rutas),
                              "archivos_en_impacto":v["archivos_total"],"grupos":len(gs),
                              "pendiente":v["estados"].get("pendiente",0),"aplicado":v["estados"].get("aplicado",0),
                              "verificado":v["estados"].get("verificado",0),"desactualizado":v["estados"].get("desactualizado",0),
                              "sin_huella":v["estados"].get("sin_huella",0),
                              "sin_enlaces_conocidos":len(v["sin_enlaces"]),"recortado":v["recortado"]})
                for r in rutas:origins.append({"ruta":r,"categoria":plan["categoria"],"clave":clave,"enlaces":"SIN_ENLACES_CONOCIDOS" if r in v["sin_enlaces"] else "EN_GRAFO"})
                for g in gs:
                    groups.append({"clave":clave,"categoria":plan["categoria"],"grupo":g["grupo"],"archivos":g["archivos"],
                                   "estado":g["estado"],"huella":g["huella"] or "SIN_HUELLA",
                                   "usa_grupos_total":g["usa_grupos_total"],"usa_grupos":";".join(g["usa_grupos"]) or "NINGUNO_CONOCIDO",
                                   "evidencia":g["evidencia"] or "SIN_MARCA"})
                print(f"{clave}: {len(rutas)} origenes, {len(gs)} grupos, {v['estados']}",flush=True)
            except Exception as e:
                problems.append({"clave":clave,"categoria":plan["categoria"],"origenes":len(rutas),"error":str(e)[:800]})
                print("BLOCK",clave,str(e)[:150],flush=True)
    finally:
        sg.close()
    if not args.refresh:
        (OUT/"REGISTRO.json").write_text(json.dumps(wanted,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
    # Link contract categories to component categories; task status remains evidentiary, not a blanket group mark.
    mapa={
        "Arranque":["Arranque C y EFI","Arranque y sesiones","Construcción y empaquetado"],
        "Gráficos":["Grafito KMS / Vulkan","Grafito geometría / shell","GPU y pantalla","Laboratorio gráfico"],
        "Wayland y ventanas":["Grafito Wayland/X11","Grafito KMS / Vulkan","Grafito geometría / shell","Interfaz y ergonomía"],
        "X11 y gaming":["Grafito Wayland/X11","Juegos y aplicaciones","GPU y pantalla"],
        "Seguridad":["Guardianes producción","Guardianes laboratorio","Seguridad y actualizaciones","Caja y aislamiento"],
        "Servicios y recursos":["Recursos y diagnóstico","Herramientas Rust Ring 3","Red y hora","Audio","Caja y aislamiento"],
        "Independencia Arch":["ULTRA PKG","Construcción y empaquetado","Configuración / activos"],
        "Archivos y recuperación":["Almacenamiento y archivos","Arranque y sesiones","Caja y aislamiento"],
        "SUPER GRAFO":["Herramientas Rust Ring 3","Pruebas y verificación","Construcción y empaquetado"],
    }
    plan_cat=defaultdict(list)
    for p in plans:plan_cat[p["categoria"]].append(p["clave"])
    tareas=[]
    for c in contracts:
        cats=mapa.get(c["categoria"],[])
        keys=sorted({key for cat in cats for key in plan_cat[cat]})
        estado=c["estado"]
        tareas.append({"id":c["id"],"tipo":"CONTRATO","categoria":c["categoria"],"titulo":c["contrato"],
          "estado":estado,"prioridad":c["prioridad"],"planes":";".join(keys),
          "cantidad_elementos":1,"evidencia":c["evidencia"],"criterio_cierre":c["criterio_mejora"]})
    for cat,rs in sorted(porcat.items()):
        tareas.append({"id":"SRC-"+slug(cat),"tipo":"COMPONENTES","categoria":cat,"titulo":"Revisar grupos de impacto del código y activos",
          "estado":"PENDIENTE_GRUPOS","prioridad":min(c["prioridad"] for c in comps if c["categoria"]==cat),
          "planes":";".join(plan_cat[cat]),"cantidad_elementos":len(rs),"evidencia":"COMPONENTES.tsv",
          "criterio_cierre":"Revisar referencias y consumidores, registrar pruebas por grupo y actualizar huella exacta."})
    for cat,num in sorted(Counter(x["categoria"] for x in pk).items()):
        tareas.append({"id":"PKF-"+slug(cat),"tipo":"FAMILIA_PAQUETES","categoria":cat,
          "titulo":"Verificar ABI, proveedor y comportamiento de paquetes de la familia","estado":"PENDIENTE_PRUEBAS_INDIVIDUALES","prioridad":"P1",
          "planes":";".join(plan_cat["ULTRA PKG"]+plan_cat["Construcción y empaquetado"]),
          "cantidad_elementos":num,"evidencia":"PAQUETES.tsv y DEPENDENCIAS.tsv","criterio_cierre":"Pruebas funcionales y ABI, manifestar origen; migración independiente sin romper consumidores."})
    componente_rutas={r["ruta"] for r in comps}
    otras=Counter(x["categoria"] for x in inventory if x["ruta"] not in componente_rutas)
    for cat,num in sorted(otras.items()):
        tareas.append({"id":"DOC-"+slug(cat),"tipo":"DOCUMENTACION_EVIDENCIA","categoria":cat,"titulo":"Mantener inventario y vigencia de documentos y evidencias","estado":"INVENTARIADO_NO_EJECUTABLE","prioridad":"P2",
         "planes":"","cantidad_elementos":num,"evidencia":"INVENTARIO-REPOSITORIO.tsv","criterio_cierre":"Clasificar y conservar por hash, versión, alcance y relación con contratos; no declarar pruebas por existencia."})
    tareas.sort(key=lambda t:(t["prioridad"],t["tipo"],t["id"]))
    prev=target/"GRUPOS.tsv"
    if not prev.exists() and args.runtime_only:prev=OUT/"GRUPOS.tsv"
    old={}
    if prev.is_file():
        with prev.open(encoding="utf8",newline="") as f:
            old={(r["clave"],r["grupo"]):(r["huella"],r["estado"]) for r in csv.DictReader(f,delimiter="\t")}
    new={(r["clave"],r["grupo"]):(r["huella"],r["estado"]) for r in groups}
    changes=[]
    for k in sorted(old.keys()|new.keys()):
        if old.get(k)!=new.get(k):
            changes.append({"clave":k[0],"grupo":k[1],"antes":str(old.get(k,"NUEVO")),"ahora":str(new.get(k,"AUSENTE"))})
    meta=[{"ruta":c["ruta"],"categoria":c["categoria"],"estado":"METADATO_NO_INDEXADO","criterio":"Revisar reglas de exclusion del indice; no asignar evidencia funcional."} for c in no_indexados]
    fuentes_actuales=set(subprocess.check_output(["git","ls-files","--cached","--others","--exclude-standard","-z","--","src","scripts","C++","ASM","config","Museo"],cwd=ROOT).decode("utf8").rstrip("\0").split("\0"))
    nuevas=sorted(fuentes_actuales-componente_rutas-{""})
    nuevas_filas=[{"ruta":r,"estado":"PENDIENTE_NUEVO" if (ROOT/r).is_file() else "AUSENTE",
                  "criterio":"Clasificar y crear plan adicional sin modificar el registro base."} for r in nuevas]
    for n,rs in [("NUEVOS.tsv",nuevas_filas),("META-NO-INDEXADO.tsv",meta),("PLANES.tsv",plans),("GRUPOS.tsv",groups),("ORIGENES.tsv",origins),("TAREAS.tsv",tareas),("BLOQUEOS.tsv",problems),("CAMBIOS.tsv",changes)]:
        if rs: escribir_tsv(target/n,rs)
        elif (target/n).exists(): (target/n).unlink()
    suma={"planes":len(plans),"planes_previstos":len(wanted),"origenes":len(origins),"origenes_previstos":len(comps)-len(meta),"metadatos_no_indexados":len(meta),"componentes_cubiertos":len(origins)+len(meta),
          "grupos_plan":len(groups),"estados_grupos":dict(Counter(x["estado"] for x in groups)),
          "tareas":len(tareas),"tipos_tareas":dict(Counter(t["tipo"] for t in tareas)),"contratos":len(contracts),"paquetes":len(pk),
          "documentacion_evidencia":sum(otras.values()),"planes_recortados":sum(p["recortado"] for p in plans),
          "origenes_sin_enlaces":sum(r["enlaces"]=="SIN_ENLACES_CONOCIDOS" for r in origins),
          "bloqueados":len(problems),"cambios_detectados":len(changes),"nuevos_fuera_de_base":len(nuevas_filas),
          "nota":"Grupos pueden solaparse entre planes, estados no son certificacion; tareas de paquetes referencian metadata, no codigo upstream."}
    (target/"RESUMEN.json").write_text(json.dumps(suma,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
    print(json.dumps(suma,ensure_ascii=False),flush=True)
    if problems or len(origins)+len(meta)!=len(comps):raise SystemExit(2)
if __name__=="__main__":main()
