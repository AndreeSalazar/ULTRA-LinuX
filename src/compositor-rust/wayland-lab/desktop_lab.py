#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Actual GTK3 clients for the private Grafito desktop laboratory.
Presentation prototype; mixer policy, window state and rendering are Rust.
"""
import datetime
import json
import os
import pathlib
import re
import socket
import subprocess
import sys
import threading
import gi
gi.require_version("Gtk","3.0")
gi.require_version("Gdk","3.0")
from gi.repository import Gtk, Gdk, GLib

if os.environ.get("WAYLAND_DISPLAY")!="grafito-lab" or os.environ.get("GDK_BACKEND")!="wayland":
    raise SystemExit("private Grafito session only")
runtime=pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
role=sys.argv[1]
demo="--demo" in sys.argv[2:]
css=Gtk.CssProvider()
css.load_from_data(b"""
* { font-family: "Sans"; }
window { background-color:#101319; color:#e6edf3; }
#bar { background-color:#0c1015; border-bottom:1px solid #25303b; }
#dock { background-color:#0c1015; border-top:1px solid #25303b; }
#brand { font-size:18px; font-weight:800; color:#f1f5f8; }
#cyan { color:#39d1e5; font-weight:700; font-size:13px; }
#muted { color:#98a5b3; font-size:13px; }
#workspace { background-image:none; background-color:#151b22; color:#a6b3c0; border:1px solid #25303b; border-radius:7px; min-width:24px; min-height:22px; padding:3px 6px; box-shadow:none; text-shadow:none; }
#workspace.active { background-image:none; background-color:#17404a; border-color:#39d1e5; color:#e5fbff; }
#card { background-color:#1c222b; border:1px solid #303c48; border-radius:12px; padding:14px; }
#header { font-size:27px; font-weight:800; color:#f0f4f8; }
#subtitle { font-size:13px; color:#9ba9b7; }
#big { font-size:38px; font-weight:800; color:#e9f4f7; }
#label { font-size:15px; color:#e2e9ef; font-weight:600; }
#good { color:#75e4ba; font-size:14px; font-weight:700; }
#command { background-image:none; background-color:#252e38; border:1px solid #384857; border-radius:7px; color:#e3eaf0; box-shadow:none; text-shadow:none; padding:9px 14px; }
#command:hover { background-image:none; background-color:#344454; border-color:#39d1e5; }
#boost { background-image:none; background-color:#163c43; border:1px solid #2f6b73; border-radius:7px; color:#c8f8ff; box-shadow:none; text-shadow:none; padding:9px; }
#boost:hover { background-image:none; background-color:#24515c; }
progressbar trough { background-color:#11161d; border:0; min-height:8px; border-radius:4px; }
progressbar progress { background-image:none; background-color:#39d1e5; border:0; border-radius:4px; min-height:8px; }
""")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
Gtk.Settings.get_default().set_property("gtk-enable-animations",False)
def label(text,name="label"):
    w=Gtk.Label(label=text,xalign=0);w.set_name(name);return w
def text_if_changed(widget,text):
    if widget.get_text()!=text:widget.set_text(text)
def button(text,name="command"):
    w=Gtk.Button(label=text);w.set_name(name);return w
def box(direction=Gtk.Orientation.VERTICAL,spacing=10,pad=0,name=None):
    w=Gtk.Box(orientation=direction,spacing=spacing)
    if name:w.set_name(name)
    for side in ("top","bottom","start","end"):getattr(w,"set_margin_"+side)(pad)
    return w
def add(parent,child,expand=False):
    parent.pack_start(child,expand,expand,0);return child
def write_marker(name,text):
    p=runtime/name
    if not p.exists():p.write_text(text,encoding="utf-8")
def lab_renderer():
    # The isolated harness selects and asserts the server backend.
    return {"egl": "EGL/GLES", "pixman": "Pixman"}.get(os.environ.get("GRAFITO_LAB_RENDERER"), "no verificado")
def status():
    try:return json.loads((runtime/"grafito-status.json").read_text())
    except (OSError,ValueError):return {}
def ram():
    try:
        d={line.split(":")[0]:int(line.split()[1]) for line in pathlib.Path("/proc/meminfo").read_text().splitlines() if len(line.split())>=2}
        t=d["MemTotal"];a=d["MemAvailable"];return ((t-a)/1048576,t/1048576)
    except (OSError,ValueError,KeyError):return (0,0)
def workspace(n):
    with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as sock:
        sock.sendto(f"workspace:{n}".encode(),str(runtime/"grafito-control.sock"))

def make_shell():
    gi.require_version("GtkLayerShell","0.1")
    from gi.repository import GtkLayerShell as LS
    if not LS.is_supported():raise RuntimeError("layer-shell not advertised")
    def layer(name,edge,height):
        w=Gtk.Window();w.set_decorated(False);w.set_default_size(1280,height)
        w.set_size_request(-1,height)
        LS.init_for_window(w);LS.set_namespace(w,name);LS.set_layer(w,LS.Layer.TOP)
        for side in (edge,LS.Edge.LEFT,LS.Edge.RIGHT):LS.set_anchor(w,side,True)
        LS.set_exclusive_zone(w,height)
        return w
    top=layer("grafito-topbar",LS.Edge.TOP,48)
    top.set_name("bar")
    row=box(Gtk.Orientation.HORIZONTAL,14,7)
    top.add(row)
    add(row,label("●  GRAFITO","brand"))
    add(row,label("ULTRA","cyan"))
    ws=box(Gtk.Orientation.HORIZONTAL,4)
    add(row,ws)
    buttons=[]
    for n in range(1,10):
        b=button(str(n),"workspace");b.connect("clicked",lambda _,i=n:workspace(i));add(ws,b);buttons.append(b)
    add(row,Gtk.Box(),True)
    info=label("Conectando…","muted")
    add(row,info)
    dock=layer("grafito-dock",LS.Edge.BOTTOM,50)
    dock.set_name("dock")
    foot=box(Gtk.Orientation.HORIZONTAL,18,9)
    dock.add(foot)
    add(foot,label("◉  SESIÓN DE LABORATORIO","cyan"))
    add(foot,Gtk.Box(),True)
    add(foot,label("CABINA  /  SONIDO","brand"))
    add(foot,Gtk.Box(),True)
    add(foot,label("WAYLAND  ·  "+lab_renderer().upper(),"muted"))
    top.show_all();dock.show_all()
    stage=[0]
    last_active=[None]
    def update():
        data=status();active=data.get("workspace",0)
        if active!=last_active[0]:
            for n,b in enumerate(buttons,1):
                ctx=b.get_style_context()
                if n==active:ctx.add_class("active")
                else:ctx.remove_class("active")
            last_active[0]=active
        used,total=ram()
        now=datetime.datetime.now().strftime("%H:%M")
        text_if_changed(info,f"RAM {used:.2f}/{total:.2f} GiB   |   {now}   |   QEMU")
        if data.get("layers",0)>=2 and data.get("windows")==2:
            if demo and stage[0]==0 and active==1:
                buttons[1].emit("clicked");stage[0]=1
            elif demo and stage[0]==1 and active==2:
                buttons[0].emit("clicked");stage[0]=2
            elif demo and stage[0]==2 and active==1 and data.get("visible")==2:
                write_marker("desktop-shell.ok","layer-shell 2, workspace 2 and back to 1\n");stage[0]=3
            elif not demo:write_marker("desktop-shell.ok","layer-shell ready\n")
        return True
    GLib.timeout_add(350,update)
    GLib.timeout_add_seconds(15,lambda:(top.destroy(),dock.destroy(),Gtk.main_quit(),False)[-1])
    Gtk.main()

def native_app(title,desc):
    w=Gtk.Window(title=title);w.set_decorated(False);w.set_default_size(600,590)
    root=box(spacing=15,pad=24);w.add(root)
    add(root,label("GRAFITO  /  "+title.upper(),"cyan"))
    add(root,label(title,"header"));add(root,label(desc,"subtitle"))
    w.connect("destroy",Gtk.main_quit)
    return w,root

def make_cabina():
    w,root=native_app("Cabina","Estado medido del entorno de prueba")
    card=add(root,box(spacing=7,pad=0,name="card"))
    add(card,label("MEMORIA DE LA VM","cyan"))
    mem=add(card,label("—","big"))
    progress=add(card,Gtk.ProgressBar())
    add(card,label("Memoria disponible considerada por /proc/meminfo","muted"))
    card=add(root,box(spacing=8,name="card"))
    add(card,label("COMPOSITOR","cyan"))
    state=add(card,label("Esperando datos…","label"))
    add(card,label("Wayland  ·  Layer-shell  ·  "+lab_renderer(),"label"))
    add(card,label("Salida de laboratorio 1280 × 720","muted"))
    add(card,label("GPU física: no conectada","muted"))
    add(root,Gtk.Box(),True)
    add(root,label("ULTRA  •  LECTURA REAL SOLO MIENTRAS ESTÁ ABIERTA","muted"))
    def update():
        used,total=ram();text_if_changed(mem,f"{used:.2f} GiB / {total:.2f} GiB")
        if total>0 and abs(progress.get_fraction()-min(1,used/total))>=.01:progress.set_fraction(min(1,used/total))
        data=status()
        text_if_changed(state,f"Escritorio {data.get('workspace','—')}  ·  {data.get('visible','—')} ventanas visibles")
        return True
    update();GLib.timeout_add(1000,update)
    w.show_all();write_marker("desktop-cabina.ok","GTK cabina ready\n")
    GLib.timeout_add_seconds(14,lambda:(w.destroy(),False)[1]);Gtk.main()

def make_audio():
    w,root=native_app("Sonido","Ganancia maestra y control de la salida virtual")
    card=add(root,box(spacing=9,name="card"))
    add(card,label("SALIDA  /  GRAFITO_TEST" if os.environ.get("GRAFITO_TEST_SINK_ID") else "SALIDA  /  PREDETERMINADA","cyan"))
    level=add(card,label("—","big"))
    bar=add(card,Gtk.ProgressBar())
    mute=add(card,label("Consultando PipeWire…","muted"))
    actions=add(root,box(Gtk.Orientation.HORIZONTAL,8))
    controls=[]
    for text,cmd in [("− 5%","lower"),("+ 5%","raise"),("Silencio","mute"),("100%","normal")]:
        b=button(text);controls.append((b,[cmd]));add(actions,b,True)
    card=add(root,box(spacing=8,name="card"))
    add(card,label("AMPLIFICACIÓN EXPLÍCITA","cyan"))
    boosts=add(card,box(Gtk.Orientation.HORIZONTAL,6))
    demo_button=None
    for pct in (125,150,200,300,400,500):
        b=button(f"{pct}%","boost");controls.append((b,["boost",str(pct)]));add(boosts,b,True)
        if pct==125:demo_button=b
    hint=add(root,label("Ganancia alta puede producir clipping. No es potencia acústica.","muted"))
    add(root,Gtk.Box(),True)
    state=[False,False] # busy / demo invoked
    def invoke(args):
        if state[0]:return
        state[0]=True
        for b,_ in controls:b.set_sensitive(False)
        def worker():
            cmd=["/usr/local/bin/grafito-audio"]
            sink=os.environ.get("GRAFITO_TEST_SINK_ID")
            if sink:cmd += ["--test-sink",sink]
            try:
                result=subprocess.run(cmd+args,capture_output=True,text=True,timeout=6,check=True)
                m=re.fullmatch(r"volume=(\d+) muted=(true|false)",result.stdout.strip())
                if not m:raise ValueError("unrecognized audio state")
                GLib.idle_add(done,int(m[1]),m[2]=="true",None)
            except Exception as e:GLib.idle_add(done,0,False,str(e))
        threading.Thread(target=worker,daemon=True).start()
    def done(p,is_muted,error):
        state[0]=False
        for b,_ in controls:b.set_sensitive(True)
        if error:
            level.set_text("—");mute.set_text("Salida no disponible");print("GRAFITO_PANEL_AUDIO_FAILED",error,flush=True);return False
        level.set_text(f"{p}%");bar.set_fraction(min(1,p/500))
        mute.set_text("Silenciado" if is_muted else "Salida activa · lectura confirmada")
        mute.set_name("good")
        print(f"GRAFITO_PANEL_AUDIO_STATE volume={p} muted={is_muted}",flush=True)
        if demo and not state[1]:
            state[1]=True
            GLib.timeout_add(350,lambda:(demo_button.emit("clicked"),False)[1])
        elif p==125 and demo:write_marker("desktop-audio.ok","UI boost 125% confirmed by PipeWire\n")
        return False
    for b,args in controls:b.connect("clicked",lambda _,a=args:invoke(a))
    w.show_all();invoke(["status"])
    GLib.timeout_add_seconds(14,lambda:(w.destroy(),False)[1]);Gtk.main()

if role=="shell":make_shell()
elif role=="cabina":make_cabina()
elif role=="audio":make_audio()
else:raise SystemExit("role shell|cabina|audio")
