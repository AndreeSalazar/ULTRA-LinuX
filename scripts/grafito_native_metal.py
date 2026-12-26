#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
'''Physical WSI laboratory. Uses Cage as temporary seat, not Hyprland.
No root, KMS takeover, boot changes or application execution.'''
import argparse,hashlib,os,platform,re,shutil,subprocess,tempfile
from pathlib import Path
SHA="1e3d15d34913a81c76c9abe8321d4a9a5790807bb667dd4fcb6327c13ce1eb1e"
NAME="grafito-vivo-vulkan-032"
def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def verified(p):
    return p.is_file() and not p.is_symlink() and digest(p)==SHA
def hyprland_running():
    for p in Path("/proc").glob("[0-9]*/comm"):
        try:
            if p.read_text().strip().lower() in ("hyprland","start-hyprland"):return True
        except (OSError,UnicodeError):pass
    return False
def physical():
    cpu=Path("/proc/cpuinfo").read_text(errors="replace")
    dmi=" ".join(p.read_text(errors="replace") for p in map(Path,("/sys/class/dmi/id/sys_vendor","/sys/class/dmi/id/product_name")) if p.exists())
    return not(re.search(r"\bhypervisor\b",cpu) or re.search(r"qemu|virtualbox|vmware|virtual machine|kvm|bochs|xen",dmi,re.I))
def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--self-test",action="store_true")
    ap.add_argument("--nested",action="store_true",help="Probar dentro de un compositor existente, NO perfil independiente")
    a=ap.parse_args();src=Path(__file__).resolve().parent/NAME
    if not verified(src):raise SystemExit("ELF ausente o SHA256 incorrecto")
    if a.self_test:print("GRAFITO_METAL_PROFILE_SELF_TEST PASS");return
    if platform.system()!="Linux" or os.geteuid()!=1000:raise SystemExit("Ejecutar como ultra UID 1000")
    if not physical():raise SystemExit("Perfil METAL requiere hardware fisico")
    if not os.environ.get("WAYLAND_DISPLAY"):raise SystemExit("Se requiere la sesion Wayland de prueba")
    if not a.nested:
        if os.environ.get("ULTRA_COMPOSITOR")!="cage" or os.environ.get("ULTRA_RENDER_MODE")!="nvidia":
            raise SystemExit("Inicia desde la consola con ultra-escritorio --nvidia; Cage temporal")
        if hyprland_running():raise SystemExit("Hyprland sigue activo; no se termina automaticamente")
    mode="NESTED" if a.nested else "METAL_CAGE_SIN_HYPRLAND"
    out=Path(tempfile.mkdtemp(prefix="grafito-metal-wsi-",dir=Path.home()))
    env=dict(os.environ)
    for k in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE","VK_LAYER_PATH","VK_ADD_LAYER_PATH","LIBGL_ALWAYS_SOFTWARE","MESA_LOADER_DRIVER_OVERRIDE","GALLIUM_DRIVER"):
        env.pop(k,None)
    report=out/"informe.txt"
    print(f"{mode} | informe: {report}",flush=True)
    with tempfile.TemporaryDirectory(prefix="grafito-native-",dir="/tmp") as tmp:
        exe=Path(tmp)/NAME;shutil.copyfile(src,exe);exe.chmod(0o700)
        if not verified(exe):raise SystemExit("Copia temporal invalida")
        args=[str(exe),"--shell-prisma","--require-gpu","--key=super+a","--present-frames=3","--present-hold-ms=10000"]
        try:
            p=subprocess.run(args,cwd=tmp,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors="replace",timeout=45)
            log=f"{mode}\n"+p.stdout
            report.write_text(log,encoding="utf-8")
            print(log,flush=True)
            if p.returncode or "GRAFITO_WSI_PRESENT_PASS frames=3 hardware=true" not in log:
                raise SystemExit("METAL_WSI_FAIL: revisa informe; se recupera consola")
            print("METAL_WSI_PASS: 3 callbacks, no readback en el cliente; saliendo a consola")
        except subprocess.TimeoutExpired as e:
            log=(e.stdout or b"").decode(errors="replace") if isinstance(e.stdout,bytes) else (e.stdout or "")
            report.write_text(mode+"\nTIMEOUT\n"+log,encoding="utf-8")
            raise SystemExit("METAL_WSI_TIMEOUT: regreso a consola")
if __name__=="__main__":main()
