#!/usr/bin/env python3
"""Register narrow release-specific impact plans; mark only deployed origin groups."""
import argparse, json, runpy
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
P=runpy.run_path(str(ROOT/"scripts/organizar_planes_super_grafo.py"))
PLANES={
 "ultra-grafito-050-steam":[
  "src/rootfs/bin/steam","src/compositor-rust/kms-lab/src/native_app.rs",
  "src/compositor-rust/kms-lab/src/vulkan_bridge.rs","src/compositor-rust/wayland-lab/src/x11.rs",
  "src/compositor-rust/wayland-lab/src/xauth.rs"],
 "ultra-grafito-050-atajos":[
  "src/compositor-rust/kms-lab/src/native_input.rs","src/compositor-rust/kms-lab/src/shortcut_map.rs",
  "src/compositor-rust/kms-lab/src/native_app.rs","src/compositor-rust/kms-lab/src/vulkan_bridge.rs",
  "src/compositor-rust/wayland-lab/native-editor.py"],
 "ultra-grafito-050-archivos":["src/rootfs/archivos-rust/main.rs","src/rootfs/bin/ultra-archivos"],
 "ultra-grafito-050-menu":["src/rootfs/bin/ultra-menu"],
 "ultra-grafito-050-busybox-pendiente-efi":["src/rootfs/etc/profile"],
}
p=argparse.ArgumentParser()
p.add_argument("--instalacion",type=Path)
a=p.parse_args()
ev=None
if a.instalacion:
    o=a.instalacion.resolve()
    assert o.is_relative_to((ROOT/"build").resolve()) and o.name=="installation.json"
    r=json.loads(o.read_text(encoding="utf8"))
    assert r["boot_proof"]=="ULTRA_E_BOOT_050_PASS" and r["efi_datos_generic_unchanged"]
    ev="Instalacion EROFS "+r["sha256"]+"; ELF "+r["grafito_elf"]+"; QEMU aprobado; comportamiento METAL pendiente."
sg=P["SG"](P["DEFAULT"])
result={}
try:
    _,existing=sg.paged("grupos_listar",{},"planes")
    old={x["clave"]:x for x in existing}
    for clave,rutas in PLANES.items():
        if clave not in old:sg.call("grupos_crear",{"clave":clave,"rutas":rutas,"profundidad":5,"limite":1})
        v,gs=sg.paged("grupos_estado",{"clave":clave},"grupos")
        assert set(v["origenes"])==set(rutas) and not v["recortado"]
        if ev and "pendiente-efi" not in clave:
            # Only origins are deployed by this release. Consumers/references need their own tests.
            for g in gs:
                if g["grupo"].startswith("origen:") and g["huella"]:
                    sg.call("grupos_marcar",{"clave":clave,"grupo":g["grupo"],"huella":g["huella"],
                        "estado":"aplicado","evidencia":ev})
            v,gs=sg.paged("grupos_estado",{"clave":clave},"grupos")
        result[clave]={"origenes":v["origenes"],"estados":v["estados"],"grupos":gs}
        print(clave,v["estados"],flush=True)
finally:sg.close()
o=ROOT/"evidencias/grafito-050-qemu-2026-12-26/grupos-release.json"
o.write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
