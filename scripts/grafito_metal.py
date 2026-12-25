#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Grafito METAL: isolated, bounded physical EGL probe. No DRM master."""
import argparse, hashlib, os, platform, re, shutil, stat, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
HEADER = b"P6\n1280 720\n255\n"
BINARY_SHA = "b2e0206adbf230f411aeeaa821d92c990fb54df91e461fd6fcdfbfa6c6039a10"

def pixels(data):
    if not data.startswith(HEADER) or len(data) != len(HEADER)+1280*720*3:
        raise RuntimeError("Framebuffer incompleto")
    p = data[len(HEADER):]
    counts = [sum(p[i:i+3] == c for i in range(0,len(p),3))
              for c in (bytes.fromhex("33ccff"), bytes.fromhex("c77dff"))]
    if min(counts) < 30000:
        raise RuntimeError(f"Colores de clientes ausentes: {counts}")
    return counts

def candidates():
    result = []
    for node in sorted(Path("/dev/dri").glob("renderD*")):
        if not re.fullmatch(r"renderD\d+", node.name) or not stat.S_ISCHR(node.stat().st_mode):
            continue
        dev = Path("/sys/class/drm") / node.name / "device"
        try:
            vendor = (dev/"vendor").read_text().strip()
            device = (dev/"device").read_text().strip()
            driver = (dev/"driver").resolve(strict=True).name
            pci = dev.resolve(strict=True).name
            cls = (dev/"class").read_text().strip()
        except OSError:
            continue
        if vendor in ("0x10de","0x1002","0x8086") and cls.startswith("0x03") and re.fullmatch(r"[0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\.[0-7]", pci):
            result.append((node,vendor,device,driver,pci))
    return result

def wait_until(pred, process, seconds=8):
    deadline = time.monotonic()+seconds
    while time.monotonic()<deadline:
        if pred():
            return
        if process.poll() is not None:
            raise RuntimeError(f"Compositor salió: {process.returncode}")
        time.sleep(.05)
    raise RuntimeError("Tiempo de espera agotado")

def pss(pid):
    try:
        return next(x.strip() for x in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines() if x.startswith("Pss:"))
    except (OSError,StopIteration):
        return "Pss: no disponible"

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--device", help="Render node exacto, p.ej. /dev/dri/renderD128")
    ap.add_argument("--self-test", action="store_true")
    args=ap.parse_args()
    if args.self_test:
        frame=HEADER+bytes.fromhex("33ccff")*(1280*360)+bytes.fromhex("c77dff")*(1280*360)
        assert pixels(frame)==[460800,460800]
        for invalid in (frame[:-1], HEADER+bytes(1280*720*3)):
            try: pixels(invalid)
            except RuntimeError: pass
            else: raise AssertionError("accepted invalid framebuffer")
        print("SELF_TEST PASS: two colors, truncated and empty rejected")
        return
    if platform.system()!="Linux" or os.geteuid()==0:
        raise RuntimeError("Ejecutar desde la sesión normal de ULTRA-LinuX, sin sudo")
    # No VM claims: check obvious hypervisor and DMI evidence. This isn't
    # a proof against a hypervisor deliberately hiding itself.
    cpu=Path("/proc/cpuinfo").read_text(errors="replace")
    dmi=" ".join(p.read_text(errors="replace") for p in
                (Path("/sys/class/dmi/id/sys_vendor"),Path("/sys/class/dmi/id/product_name")) if p.exists())
    if re.search(r"\bhypervisor\b",cpu) or re.search(r"qemu|virtualbox|vmware|virtual machine|kvm|bochs|xen",dmi,re.I):
        raise RuntimeError("Perfil METAL rechazado: hipervisor detectado")
    choices=candidates()
    if args.device:
        choices=[c for c in choices if str(c[0])==args.device]
    if len(choices)!=1:
        raise RuntimeError("Se requiere una GPU PCI inequívoca; disponibles: "+repr(choices))
    node,vendor,device,driver,pci=choices[0]
    if not os.access(node,os.R_OK|os.W_OK):
        raise RuntimeError(f"Sin permiso de usuario para {node}; no se modifica el permiso")
    source=ROOT/"grafito-wayland-lab"
    if hashlib.sha256(source.read_bytes()).hexdigest()!=BINARY_SHA:
        raise RuntimeError("SHA-256 del ejecutable no coincide con Grafito 0.13")
    out=Path(tempfile.mkdtemp(prefix="grafito-metal-",dir=Path.home()))
    os.chmod(out,0o700)
    print(f"Informe: {out}",flush=True)
    runtime=Path(tempfile.mkdtemp(prefix="grafito-metal-",dir="/tmp"))
    os.chmod(runtime,0o700)
    processes=[]
    env=dict(os.environ)
    for key in ("DISPLAY","WAYLAND_DISPLAY","WAYLAND_SOCKET","XAUTHORITY","EGL_PLATFORM","LIBGL_ALWAYS_SOFTWARE","MESA_LOADER_DRIVER_OVERRIDE","GALLIUM_DRIVER","__EGL_VENDOR_LIBRARY_FILENAMES","__EGL_VENDOR_LIBRARY_DIRS"):
        env.pop(key,None)
    env.update(XDG_RUNTIME_DIR=str(runtime),GRAFITO_REQUIRE_GPU="1",GRAFITO_EGL_DEVICE=str(node))
    report=[f"METAL EGL OFFSCREEN; NO KMS/SCANOUT; {platform.release()}",
            f"GPU {node} PCI {pci} vendor={vendor} device={device} driver={driver}",
            f"SHA256 {BINARY_SHA}"]
    status="FAIL"
    try:
        binary=runtime/"grafito-wayland-lab"
        shutil.copyfile(source,binary)
        binary.chmod(0o700)
        with (out/"smoke.log").open("wb") as log:
            t=time.monotonic()
            subprocess.run([str(binary),"--egl-smoke"],env=env,stdout=log,stderr=log,check=True,timeout=25)
            report.append(f"Smoke EGL/Pixman: {(time.monotonic()-t)*1000:.0f} ms (incluye arranque y readback)")
        smoke=(out/"smoke.log").read_text(errors="replace")
        if "GRAFITO_EGL_SMOKE_OK" not in smoke:
            raise RuntimeError("Smoke sin validación exacta de píxeles")
        report.extend(x for x in smoke.splitlines() if x.startswith("GRAFITO_EGL_DEVICE") or x.startswith("GRAFITO_BACKEND"))
        with (out/"server.log").open("wb") as log:
            server=subprocess.Popen([str(binary),str(runtime/"frame.ppm"),"20","--egl","--capture-on-request"],env=env,stdout=log,stderr=log)
            processes.append(server)
            wait_until(lambda:(runtime/"grafito-lab").is_socket(),server)
            report.append("Compositor reposo "+pss(server.pid))
            for name,color in (("cyan","33ccff"),("violet","c77dff")):
                with (out/(name+".log")).open("wb") as cl:
                    processes.append(subprocess.Popen([sys.executable,"-B",str(ROOT/"probe.py"),color,str(runtime/(name+".ok"))],env=env,stdout=cl,stderr=cl))
            wait_until(lambda:all((runtime/(name+".ok")).is_file() for name in ("cyan","violet")),server)
            (runtime/"frame.request").touch(exist_ok=False)
            wait_until(lambda:(runtime/"frame.ppm").is_file(),server,3)
            counts=pixels((runtime/"frame.ppm").read_bytes())
            report.append(f"Wayland: 2 callbacks; pixels cyan/violeta={counts}")
            report.append("Compositor activo "+pss(server.pid))
            shutil.copyfile(runtime/"frame.ppm",out/"frame.ppm")
            for p in processes[1:]:
                if p.wait(timeout=6)!=0: raise RuntimeError("Cliente Wayland falló")
            if server.wait(timeout=25)!=0: raise RuntimeError("Salida del compositor falló")
        logs=(out/"server.log").read_text(errors="replace")
        if "GRAFITO_BACKEND egl renderer=" not in logs or "GRAFITO_DONE" not in logs:
            raise RuntimeError("EGL no finalizó correctamente")
        report.extend(x for x in logs.splitlines() if x.startswith(("GRAFITO_BACKEND","GRAFITO_RENDER_STATS","GRAFITO_DONE")))
        status="PASS"
    except Exception as e:
        report.append(f"ERROR {e}")
        raise
    finally:
        for p in reversed(processes):
            if p.poll() is None:
                p.terminate()
                try:p.wait(timeout=2)
                except subprocess.TimeoutExpired:p.kill();p.wait()
        shutil.rmtree(runtime)
        report.append("RESULTADO="+status)
        (out/"informe.txt").write_text("\n".join(report)+"\n")
        print("\n".join(report),flush=True)

if __name__=="__main__":
    try:main()
    except Exception as e:
        print(f"METAL: {e}",file=sys.stderr)
        sys.exit(1)
