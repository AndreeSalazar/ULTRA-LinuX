#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Interactive Grafito Vulkan preview inside a normal GTK window.
GPU draws every preview frame in one persistent Vulkan process; GTK presents raw RGB.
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
import queue
import re
import time

SHA="f703acd90d42b5779bafd33472033c421375cd0771c07664c869d7b4154c2855"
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

def render(exe,out,events,software,motion=None,style='--shell'):
    # Unique frame dir, no overwriting arbitrary files.
    tmp=tempfile.TemporaryDirectory(prefix="frame-",dir=out)
    folder=pathlib.Path(tmp.name)
    env=dict(os.environ)
    if not software:
        for key in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE","VK_LAYER_PATH","VK_ADD_LAYER_PATH"):
            env.pop(key,None)
    clock=datetime.datetime.now().strftime("%H:%M")
    cmd=[str(exe),style,f"--clock={clock}",*events]
    if not software:cmd.append("--require-gpu")
    if motion is not None:cmd.append(f"--motion-ms={motion}")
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

class PipeRenderer:
    # One child, one reader, one bounded response queue. No capture files.
    def __init__(self,exe,out,software,clock=None,style='--shell'):
        env=dict(os.environ)
        if not software:
            for key in ("VK_DRIVER_FILES","VK_ICD_FILENAMES","VK_ADD_DRIVER_FILES","VK_INSTANCE_LAYERS","VK_LOADER_DRIVERS_SELECT","VK_LOADER_DRIVERS_DISABLE","VK_LAYER_PATH","VK_ADD_LAYER_PATH"):
                env.pop(key,None)
        clock=clock or datetime.datetime.now().strftime("%H:%M")
        args=[str(exe),style,"--stream","--stream-pipe",f"--clock={clock}"]
        if not software:args.append("--require-gpu")
        self.software=software;self.responses=queue.Queue(maxsize=2)
        self.stop=threading.Event();self.hardware=False;self.frames=0;self.animating=False;self.motion_ms=0
        self.proc=subprocess.Popen(args,cwd=out,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        self.reader=threading.Thread(target=self._read,daemon=True);self.reader.start()
    def _push(self,value):
        while not self.stop.is_set():
            try:self.responses.put(value,timeout=.1);return
            except queue.Full:pass
    def _read(self):
        try:
            while not self.stop.is_set():
                line=self.proc.stdout.readline(8192)
                if not line:break
                if not line.endswith(b"\n"):raise RuntimeError("oversize or incomplete lab header")
                text=line.decode("utf-8",errors="replace").strip()
                print(text,flush=True)
                if text.startswith("VULKAN_DESKTOP_PASS "):self.hardware="hardware=true" in text
                if text.startswith("GRAFITO_FRAME "):
                    match=re.search(r"\bid=(\d+) path=pipe bytes=(\d+)",text)
                    if not match or int(match[1])!=self.frames or int(match[2])!=W*H*3:
                        raise RuntimeError("invalid Vulkan packet")
                    if not(self.software or self.hardware):raise RuntimeError("physical GPU not verified")
                    data=self.proc.stdout.read(W*H*3)
                    if len(data)!=W*H*3:raise RuntimeError("truncated RGB packet")
                    motion=re.search(r"animating=(true|false) motion_ms=(\d+)",text)
                    if not motion or int(motion[2])>240:raise RuntimeError("invalid motion header")
                    self.frames+=1;self._push(("frame",(data,motion[1]=="true",int(motion[2]))))
                elif text=="GRAFITO_STREAM_IDLE":self._push(("idle",None))
                elif text=="GRAFITO_STREAM_INVALID":self._push(("error","invalid request"))
                elif text.startswith("GRAFITO_STREAM_DONE "):break
            if not self.stop.is_set():self._push(("error","Vulkan stream ended; press R to reset"))
        except Exception as exc:self._push(("error",str(exc)))
    def receive(self):
        try:kind,data=self.responses.get(timeout=15)
        except queue.Empty:raise RuntimeError("Vulkan response timeout")
        if kind=="error":raise RuntimeError(data)
        if kind=="frame":data,self.animating,self.motion_ms=data
        return data
    def request(self,arg):
        if self.proc.poll() is not None:raise RuntimeError("Vulkan stream not running")
        self.proc.stdin.write((arg+"\n").encode("ascii"));self.proc.stdin.flush()
        return self.receive()
    def animate(self,arg,on_frame):
        # One request at a time; a slow renderer misses samples rather than
        # accumulating stale frames. Final sample is always exactly 240 ms.
        start=time.perf_counter()
        data=self.request("animate "+arg)
        while self.animating:
            if self.stop.is_set():return
            on_frame(data,False)
            elapsed=int((time.perf_counter()-start)*1000)
            target=min(240,max(self.motion_ms+1,((elapsed//16)+1)*16))
            if elapsed>=240:target=240
            delay=target/1000-(time.perf_counter()-start)
            if delay>0:time.sleep(delay)
            tick=min(240,max(target,int((time.perf_counter()-start)*1000)))
            data=self.request(f"tick={tick}")
        on_frame(data,True)

    def close(self):
        if self.stop.is_set():return
        self.stop.set()
        try:
            if self.proc.poll() is None:
                try:self.proc.stdin.write(b"quit\n");self.proc.stdin.flush()
                except (BrokenPipeError,OSError):pass
                try:self.proc.wait(timeout=2)
                except subprocess.TimeoutExpired:self.proc.terminate()
                try:self.proc.wait(timeout=2)
                except subprocess.TimeoutExpired:self.proc.kill();self.proc.wait(timeout=2)
        finally:
            if self.proc.stdin:self.proc.stdin.close()
            if self.proc.stdout:self.proc.stdout.close()
            self.reader.join(timeout=2)

def test_stream(exe,out,software):
    renderer=PipeRenderer(exe,out,software,clock="19:42")
    try:
        start=renderer.receive();assert len(start)==W*H*3
        time.sleep(.25);assert renderer.responses.empty()
        assert renderer.request("--key=super+1") is None
        t=time.perf_counter()
        after=renderer.request("--click=539,670")
        elapsed=(time.perf_counter()-t)*1000
        assert after is not None and after!=start
        # exact RGB output equals cold Vulkan renderer with fixed clock.
        args=[str(exe),"--shell","--clock=19:42","--click=539,670"]
        if not software:args.append("--require-gpu")
        with tempfile.TemporaryDirectory(dir=out) as tmp:
            subprocess.run(args,cwd=tmp,check=True,capture_output=True,timeout=20)
            expected=(pathlib.Path(tmp)/"grafito-desktop.ppm").read_bytes().split(b"\n",3)[3]
            assert after==expected
        assert not list(pathlib.Path(out).glob("grafito-frame-*.ppm"))
        print(f"GRAFITO_PIPE_PREVIEW_PASS event_rgb_ms={elapsed:.3f} frames={renderer.frames}",flush=True)
    finally:renderer.close()

def test_animation(exe,out,software):
    r=PipeRenderer(exe,out,software,clock="19:42")
    try:
        initial=r.receive()
        history=[];t=time.perf_counter()
        r.animate("--key=super+w",lambda data,final:history.append((data,final,r.motion_ms)))
        assert 2<=len(history)<=17 and history[-1][1] and history[-1][2]==240
        assert len({hashlib.sha256(x[0]).digest() for x in history})>=2
        assert r.request("tick=240") is None
        elapsed=(time.perf_counter()-t)*1000
        args=[str(exe),"--shell","--clock=19:42","--key=super+w"]
        if not software:args.append("--require-gpu")
        with tempfile.TemporaryDirectory(dir=out) as tmp:
            subprocess.run(args,cwd=tmp,check=True,capture_output=True,timeout=20)
            assert history[-1][0]==(pathlib.Path(tmp)/"grafito-desktop.ppm").read_bytes().split(b"\n",3)[3]
        r.animate("--key=escape",lambda data,final:None)
        assert r.request("--click=1100,230") is not None # reduced motion
        history=[]
        r.animate("--key=super+w",lambda data,final:history.append((data,final)))
        assert len(history)==1 and history[0][1] and not r.animating
        print(f"GRAFITO_LIVE_ANIMATION_PASS elapsed_ms={elapsed:.3f} reduced_frames=1")
    finally:r.close()

def live(exe,out,software,style):
    import gi
    gi.require_version("Gtk","3.0")
    from gi.repository import Gtk,Gdk,GdkPixbuf,GLib
    if not Gtk.init_check()[0]:raise SystemExit("No se pudo abrir GTK en la sesión; usa --captura para probar Vulkan fuera de pantalla.")
    window=Gtk.Window(title="Grafito Vivo · LAB Vulkan")
    window.set_default_size(W,H)
    area=Gtk.DrawingArea();window.add(area)
    area.add_events(Gdk.EventMask.BUTTON_RELEASE_MASK|Gdk.EventMask.POINTER_MOTION_MASK|Gdk.EventMask.LEAVE_NOTIFY_MASK)
    window.add_events(Gdk.EventMask.KEY_PRESS_MASK)
    model=Replay();state={"pix":None,"busy":False,"closed":False,"worker":None,"renderer":None,"pending":None}
    mailbox={"frame":None,"scheduled":False};mail_lock=threading.Lock()
    def draw(widget,ctx):
        w,h=widget.get_allocated_width(),widget.get_allocated_height()
        ctx.set_source_rgb(0.04,0.05,0.07);ctx.paint()
        if state["pix"] is not None:
            ox,oy,scale=viewport(w,h)
            ctx.save();ctx.translate(ox,oy);ctx.scale(scale,scale)
            Gdk.cairo_set_source_pixbuf(ctx,state["pix"],0,0);ctx.paint();ctx.restore()
        return False
    def drain():
        with mail_lock:
            item=mailbox["frame"];mailbox["frame"]=None;mailbox["scheduled"]=False
        if item is None or state["closed"]:return False
        data,error,final=item
        if error:
            window.set_title("Grafito Vivo - ERROR (R para recuperar)")
            print(error,flush=True)
        elif data is not None:
            state["pix"]=GdkPixbuf.Pixbuf.new_from_bytes(GLib.Bytes.new(data),GdkPixbuf.Colorspace.RGB,False,8,W,H,W*3)
            window.set_title("Grafito Vivo - Vulkan persistente | W: ventanas | KP: acomodar | R: reiniciar")
            area.queue_draw()
        if final:
            state["busy"]=False
            pending=state["pending"];state["pending"]=None
            if pending is not None:refresh(pending)
        return False
    def post(data,error=None,final=True):
        if state["closed"]:return
        with mail_lock:
            mailbox["frame"]=(data,error,final)
            if mailbox["scheduled"]:return
            mailbox["scheduled"]=True
        GLib.idle_add(drain)
    def refresh(arg=None,reset=False):
        if state["busy"] or state["closed"]:return
        state["busy"]=True
        def worker():
            try:
                if reset and state["renderer"] is not None:
                    state["renderer"].close();state["renderer"]=None
                if state["renderer"] is None:
                    state["renderer"]=PipeRenderer(exe,out,software,style=style)
                    data=state["renderer"].receive()
                    if arg is None:post(data);return
                r=state["renderer"]
                if arg is None:post(None)
                elif arg.startswith("--move="):post(r.request(arg))
                else:r.animate(arg,lambda data,final:post(data,final=final))
            except Exception as exc:post(None,str(exc))
        thread=threading.Thread(target=worker,daemon=True);state["worker"]=thread;thread.start()
    def act(arg):
        if state["busy"]:state["pending"]=arg
        else:refresh(arg)
    def point(event):
        return coords(event.x,event.y,area.get_allocated_width(),area.get_allocated_height())
    def click(_,e):
        p=point(e)
        if e.button==1 and p:act(f"--click={p[0]},{p[1]}")
        return True
    def move(_,e):
        if not state["busy"] and model.move(point(e)):refresh(f"--move={model.pointer[0]},{model.pointer[1]}")
        return False
    def leave(*_):
        if not state["busy"] and model.move(None):refresh("--move=0,0")
        return False
    def key(_,e):
        name=Gdk.keyval_name(e.keyval) or ""
        if name in ("r","R"):
            if not state["busy"]:
                model.events.clear();model.hover=None;model.pointer=(0,0);refresh(reset=True)
            return True
        if name in ("Tab","ISO_Left_Tab"):act("--key=alt+tab");return True
        if name=="Escape":act("--key=escape");return True
        if name in ("w","W"):act("--key=super+w");return True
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
    if state["worker"] is not None:state["worker"].join(timeout=16)
    if state["renderer"] is not None:state["renderer"].close()
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--self-test",action="store_true")
    p.add_argument("--animation-test",action="store_true",help="Verificar transiciones en vivo sin abrir GTK")
    p.add_argument("--stream-test",action="store_true",help="Verificar canal RGB persistente sin abrir GTK")
    p.add_argument("--captura",action="store_true",help="Guardar una imagen sin abrir ventana")
    p.add_argument("--estilo",choices=["prisma","grafito"],default="prisma")
    p.add_argument("--demo",choices=["inicio","maximo","mitades","lleno","gestor","espacio"],default="inicio")
    p.add_argument("--motion-ms",type=int,choices=range(321),metavar="0..320",help="Muestra diagnostica de transicion; requiere --captura")
    p.add_argument("--software",action="store_true",help="Sólo laboratorio sin GPU física")
    a=p.parse_args()
    style="--shell-prisma" if a.estilo=="prisma" else "--shell"
    if a.motion_ms is not None and not a.captura:p.error("--motion-ms requires --captura")
    if a.self_test:self_test();return
    if platform.system()!="Linux" or os.geteuid()==0:raise SystemExit("Ejecutar en ULTRA como usuario normal")
    root=pathlib.Path(__file__).resolve().parent
    source=root/"grafito-vivo-vulkan-031"
    if hashlib.sha256(source.read_bytes()).hexdigest()!=SHA:raise SystemExit("SHA256 incorrecto")
    with tempfile.TemporaryDirectory(prefix="grafito-vivo-",dir="/tmp") as tmp:
        folder=pathlib.Path(tmp);exe=folder/"grafito-vivo-vulkan";shutil.copyfile(source,exe);exe.chmod(0o700)
        if a.animation_test:test_animation(exe,folder,a.software);return
        if a.stream_test:test_stream(exe,folder,a.software);return
        if a.captura:
            events={"inicio":[],"maximo":["--key=super+kp5"],"mitades":["--key=super+kp4","--click=539,670","--key=super+kp6"],"lleno":["--click=539,670","--click=639,670","--click=689,670","--click=755,670","--click=469,670"],"gestor":["--click=539,670","--click=639,670","--click=689,670","--click=755,670","--click=469,670","--click=680,362","--key=super+w"],"espacio":["--key=super+a","--key=super+2"]}[a.demo]
            generated,path,log=render(exe,folder,events,a.software,a.motion_ms,style)
            try:
                out=pathlib.Path(tempfile.mkdtemp(prefix="grafito-vivo-",dir=pathlib.Path.home()))
                shutil.copyfile(path,out/"grafito.ppm");(out/"informe.txt").write_text(log,encoding="utf-8")
                print(f"Captura: {out/'grafito.ppm'}")
            finally:generated.cleanup()
        else:live(exe,folder,a.software,style)
if __name__=="__main__":
    main()
