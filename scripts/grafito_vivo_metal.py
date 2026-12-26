#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Interactive Grafito Vulkan preview inside a normal GTK window.
GPU draws every preview frame; GTK only presents the diagnostic PPM readback.
The window is not a compositor and never changes system settings or KMS.
"""
import argparse
import datetime
import hashlib
import os
import pathlib
import platform
import shutil
import subprocess
import tempfile
import threading

SHA="e0045ca7b121d3dc52f812e44e332cfb60c7fc1a54fe81c0eedb75980823de07"
W,H=1280,720
MAX_EVENTS=63

def viewport(w,h):
    scale=min(w/W,h/H)
    return (w-W*scale)/2,(h-H*scale)/2,scale
def coords(x,y,w,h):
    ox,oy,scale=viewport(w,h)
    if scale<=0:return None
    a,b=(x-ox)/scale,(y-oy)/scale
    return (int(a),int(b)) if 0<=a<W and 0<=b<H else None
def dock_index(p):
    if p is None:return None
    x,y=p
    for i in range(7):
        left=450+i*50+(0 if i==0 else 36 if i>=5 else 18)
        if left<=x<left+43 and 649<=y<692:return i
    return None
class Replay:
    def __init__(self):self.events=[];self.hover=None;self.pointer=(0,0)
    def action(self,e):
        if len(self.events)>=MAX_EVENTS:return False
        self.events.append(e);return True
    def move(self,p):
        hover=dock_index(p)
        if self.hover==hover:return False
        self.hover=hover;self.pointer=p or (0,0);return True
    def args(self):
        return [*self.events,f"--move={self.pointer[0]},{self.pointer[1]}"]
def self_test():
    assert coords(640,360,1280,720)==(640,360)
    assert coords(0,0,1280,900) is None
    assert coords(640,450,1280,900)==(640,360)
    assert dock_index((460,660))==0
    r=Replay();assert r.move((460,660));assert not r.move((470,661))
    assert r.move((0,0));assert len(r.args())==1
    for _ in range(MAX_EVENTS):assert r.action("--key=super+1")
    assert not r.action("--key=super+2");assert len(r.args())==64
    print("GRAFITO_PREVIEW_POLICY_PASS")

def render(exe,out,events,software):
    # Unique frame dir, no overwriting arbitrary files.
    tmp=tempfile.TemporaryDirectory(prefix="frame-",dir=out)
    folder=pathlib.Path(tmp.name)
    env=dict(os.environ)
    if not software:
        for key in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE","VK_LAYER_PATH","VK_ADD_LAYER_PATH"):
            env.pop(key,None)
    clock=datetime.datetime.now().strftime("%H:%M")
    cmd=[str(exe),"--shell",f"--clock={clock}",*events]
    if not software:cmd.append("--require-gpu")
    try:
        p=subprocess.run(cmd,cwd=folder,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors="replace",timeout=20)
        path=folder/"grafito-desktop.ppm"
        if p.returncode or "VULKAN_DESKTOP_PASS" not in p.stdout or (not software and "hardware=true" not in p.stdout):
            raise RuntimeError(p.stdout[-1500:])
        data=path.read_bytes()
        if not data.startswith(b"P6\n1280 720\n255\n") or len(data)!=16+W*H*3:raise RuntimeError("invalid Vulkan frame")
        print(p.stdout,flush=True)
        return tmp,path,p.stdout
    except Exception:
        tmp.cleanup();raise

def live(exe,out,software):
    import gi
    gi.require_version("Gtk","3.0")
    from gi.repository import Gtk,Gdk,GdkPixbuf,GLib
    if not Gtk.init_check()[0]:raise SystemExit("No se pudo abrir GTK en la sesión; usa --captura para probar Vulkan fuera de pantalla.")
    window=Gtk.Window(title="Grafito Vivo · LAB Vulkan")
    window.set_default_size(W,H)
    area=Gtk.DrawingArea();window.add(area)
    area.add_events(Gdk.EventMask.BUTTON_RELEASE_MASK|Gdk.EventMask.POINTER_MOTION_MASK|Gdk.EventMask.LEAVE_NOTIFY_MASK)
    window.add_events(Gdk.EventMask.KEY_PRESS_MASK)
    model=Replay();state={"pix":None,"busy":False,"closed":False,"worker":None}
    def draw(widget,ctx):
        w,h=widget.get_allocated_width(),widget.get_allocated_height()
        ctx.set_source_rgb(0.04,0.05,0.07);ctx.paint()
        if state["pix"] is not None:
            ox,oy,scale=viewport(w,h)
            ctx.save();ctx.translate(ox,oy);ctx.scale(scale,scale)
            Gdk.cairo_set_source_pixbuf(ctx,state["pix"],0,0);ctx.paint();ctx.restore()
        return False
    def done(tmp,path,error):
        try:
            if state["closed"]:return False
            if error:
                window.set_title("Grafito Vivo · ERROR de render (ver terminal)")
                print(error,flush=True)
            else:
                state["pix"]=GdkPixbuf.Pixbuf.new_from_file(str(path))
                window.set_title("Grafito Vivo · LAB Vulkan | R: reiniciar | KP 1–9: acomodar")
                area.queue_draw()
        finally:
            if tmp:tmp.cleanup()
            state["busy"]=False
        return False
    def refresh():
        if state["busy"] or state["closed"]:return
        state["busy"]=True;window.set_title("Grafito Vivo · renderizando evento…")
        events=model.args()
        def worker():
            try:
                tmp,path,_=render(exe,out,events,software)
                if state["closed"]:tmp.cleanup();return
                GLib.idle_add(done,tmp,path,None)
            except Exception as exc:
                if not state["closed"]:GLib.idle_add(done,None,None,str(exc))
        thread=threading.Thread(target=worker,daemon=True);state["worker"]=thread;thread.start()
    def act(arg):
        if state["busy"]:return
        if model.action(arg):refresh()
        else:window.set_title("Grafito Vivo · 63 eventos de laboratorio | R: reiniciar")
    def point(event):
        return coords(event.x,event.y,area.get_allocated_width(),area.get_allocated_height())
    def click(_,e):
        p=point(e)
        if e.button==1 and p:act(f"--click={p[0]},{p[1]}")
        return True
    def move(_,e):
        if not state["busy"] and model.move(point(e)):refresh()
        return False
    def leave(*_):
        if not state["busy"] and model.move(None):refresh()
        return False
    def key(_,e):
        name=Gdk.keyval_name(e.keyval) or ""
        if name in ("r","R"):
            if not state["busy"]:
                model.events.clear();model.hover=None;model.pointer=(0,0);refresh()
            return True
        if name in ("Tab","ISO_Left_Tab"):act("--key=alt+tab");return True
        if name=="Escape":act("--key=escape");return True
        if name in tuple(str(i) for i in range(1,10)):
            act(f"--key=super+{name}");return True
        keys={"KP_End":"1","KP_Down":"2","KP_Next":"3","KP_Left":"4","KP_Begin":"5","KP_Right":"6","KP_Home":"7","KP_Up":"8","KP_Prior":"9"}
        if name.startswith("KP_") and name[3:] in tuple(str(i) for i in range(1,10)):
            act(f"--key=super+kp{name[3:]}");return True
        if name in keys:act(f"--key=super+kp{keys[name]}");return True
        return False
    def close(*_):
        state["closed"]=True;Gtk.main_quit()
    area.connect("draw",draw);area.connect("button-release-event",click);area.connect("motion-notify-event",move);area.connect("leave-notify-event",leave)
    window.connect("key-press-event",key);window.connect("destroy",close)
    window.show_all();refresh();Gtk.main()
    if state["worker"] is not None:state["worker"].join(timeout=22)
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--self-test",action="store_true")
    p.add_argument("--captura",action="store_true",help="Guardar una imagen sin abrir ventana")
    p.add_argument("--demo",choices=["inicio","maximo","mitades","lleno"],default="inicio")
    p.add_argument("--software",action="store_true",help="Sólo laboratorio sin GPU física")
    a=p.parse_args()
    if a.self_test:self_test();return
    if platform.system()!="Linux" or os.geteuid()==0:raise SystemExit("Ejecutar en ULTRA como usuario normal")
    root=pathlib.Path(__file__).resolve().parent
    source=root/"grafito-vivo-vulkan"
    if hashlib.sha256(source.read_bytes()).hexdigest()!=SHA:raise SystemExit("SHA256 incorrecto")
    with tempfile.TemporaryDirectory(prefix="grafito-vivo-",dir="/tmp") as tmp:
        folder=pathlib.Path(tmp);exe=folder/"grafito-vivo-vulkan";shutil.copyfile(source,exe);exe.chmod(0o700)
        if a.captura:
            events={"inicio":[],"maximo":["--key=super+kp5"],"mitades":["--key=super+kp4","--click=539,670","--key=super+kp6"],"lleno":["--click=539,670","--click=639,670","--click=689,670","--click=755,670","--click=469,670"]}[a.demo]
            generated,path,log=render(exe,folder,events,a.software)
            try:
                out=pathlib.Path(tempfile.mkdtemp(prefix="grafito-vivo-",dir=pathlib.Path.home()))
                shutil.copyfile(path,out/"grafito.ppm");(out/"informe.txt").write_text(log,encoding="utf-8")
                print(f"Captura: {out/'grafito.ppm'}")
            finally:generated.cleanup()
        else:live(exe,folder,a.software)
if __name__=="__main__":
    main()
