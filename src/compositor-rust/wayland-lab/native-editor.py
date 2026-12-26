#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""An actual GTK3 Wayland editor, bounded by the native Grafito test session."""
import os, sys, gi, subprocess, socket
from gi.repository import GLib
from pathlib import Path
import tempfile
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk
if os.environ.get("WAYLAND_DISPLAY")!="grafito-live" or os.environ.get("GDK_BACKEND")!="wayland":
    raise SystemExit("Grafito isolated session only")
css=Gtk.CssProvider()
css.load_from_data(b"window {background:#131821;color:#e9eef5;} textview text {background:#19212c;color:#e9eef5; font-size: 16px; font-family: \"JetBrains Mono\", \"Noto Color Emoji\", monospace;} label {color:#e9eef5;} button {background:#273743;color:#e9eef5;}")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
def toggle_full(win):
    state=win.get_window().get_state() if win.get_window() else 0
    if state & Gdk.WindowState.MAXIMIZED: win.unmaximize()
    else: win.maximize()

def real_window(title):
    win=Gtk.Window(title=title)
    win.set_default_size(800,500)
    win.set_decorated(False)
    box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=10)
    box.set_border_width(16); win.add(box)
    header=Gtk.Box(spacing=8)
    name=Gtk.Label(label=title); name.set_xalign(0)
    header.pack_start(name,True,True,0)
    for label,tip,cb in [("−","Minimizar",lambda _:win.iconify()),("□","Maximizar / restaurar",lambda _:toggle_full(win)),("×","Cerrar",lambda _:win.destroy())]:
        button=Gtk.Button(label=label);button.set_tooltip_text(tip);button.set_size_request(36,32);button.connect("clicked",cb);header.pack_start(button,False,False,0)
    box.pack_start(header,False,False,0)
    win.connect("destroy",Gtk.main_quit)
    return win,box

def settings():
    win,outer=real_window("Grafito / Configuración")
    scroll=Gtk.ScrolledWindow();outer.pack_start(scroll,True,True,0)
    box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=9);scroll.add(box)
    actual=os.environ.get("GRAFITO_ACTUAL_MODE","No disponible")
    modes=list(dict.fromkeys(os.environ.get("GRAFITO_AVAILABLE_MODES","").split(",")))
    label=Gtk.Label(label="Pantalla física: "+actual+" Hz  ·  Vulkan / DRM-KMS");label.set_xalign(0);box.pack_start(label,False,False,0)
    label=Gtk.Label(label="Las aplicaciones renderizan a resolución física. Selecciona un modo para la próxima sesión. En maximizado, acerca el puntero al borde para recuperar panel y dock.");label.set_line_wrap(True);label.set_xalign(0);box.pack_start(label,False,False,0)
    status=Gtk.Label(label="La resolución no cambia hasta volver al menú y entrar en Grafito.");status.set_line_wrap(True)
    def save(_,mode):
        if mode not in modes or not mode: return
        try:
            config=Path.home()/".config";config.mkdir(mode=0o700,exist_ok=True)
            with tempfile.NamedTemporaryFile(mode="w",dir=config,prefix=".grafito-mode-",delete=False) as f:
                f.write(mode+"\n");f.flush();os.fsync(f.fileno());name=f.name
            os.replace(name,config/"grafito-display-mode")
            status.set_text("Guardado: "+mode+" Hz. Sal con Super+Shift+M y vuelve a entrar.")
        except OSError as exc: status.set_text("No se pudo guardar: "+str(exc))
    for mode in modes:
        if not mode:continue
        bt=Gtk.Button(label=mode+" Hz"+("  ·  ACTUAL" if mode==actual else ""));bt.connect("clicked",save,mode);box.pack_start(bt,False,False,0)
    box.pack_start(status,False,False,0)
    cfg=Path.home()/".config"/"grafito-appearance"
    appearance={"glass":"1","accent":"0"}
    try:
        if cfg.is_file() and not cfg.is_symlink() and cfg.stat().st_size<=128:
            for line in cfg.read_text().splitlines():
                k,_,v=line.partition("=")
                if k=="glass" and v in ("0","1"):appearance[k]=v
                if k=="accent" and v in tuple(map(str,range(5))):appearance[k]=v
    except OSError:pass
    result=Gtk.Label(label="Apariencia: guardado automático")
    def save_appearance(_,key,val):
        appearance[key]=val
        try:
            cfg.parent.mkdir(mode=0o700,exist_ok=True)
            with tempfile.NamedTemporaryFile(mode="w",dir=cfg.parent,prefix=".grafito-look-",delete=False) as f:
                f.write("glass="+appearance["glass"]+"\naccent="+appearance["accent"]+"\n");f.flush();os.fsync(f.fileno());name=f.name
            os.replace(name,cfg);result.set_text("Apariencia guardada")
        except OSError as exc:result.set_text("No se pudo guardar: "+str(exc))
    row=Gtk.Box(spacing=6)
    for title,v in [("Cristal","1"),("Mate","0")]:
        bt=Gtk.Button(label=title);bt.connect("clicked",save_appearance,"glass",v);row.pack_start(bt,True,True,0)
    box.pack_start(row,False,False,0)
    row=Gtk.Box(spacing=6)
    for i,title in enumerate(["Cian","Azul","Violeta","Ámbar","Coral"]):
        bt=Gtk.Button(label=title);bt.connect("clicked",save_appearance,"accent",str(i));row.pack_start(bt,True,True,0)
    box.pack_start(row,False,False,0);box.pack_start(result,False,False,0)
    audio=Gtk.Label(label="Audio: consultando PipeWire");audio.set_xalign(0);box.pack_start(audio,False,False,0)
    def audio_update():
        try:
            r=subprocess.run(["/usr/bin/wpctl","get-volume","@DEFAULT_AUDIO_SINK@"],capture_output=True,text=True,timeout=0.8)
            audio.set_text("Audio real: "+r.stdout.strip() if r.returncode==0 else "Audio: sin salida disponible")
        except (OSError,subprocess.TimeoutExpired):audio.set_text("Audio: servicio no disponible")
        return True
    def audio_change(_,args):
        try:subprocess.run(["/usr/bin/wpctl",*args],timeout=0.8,check=True)
        except (OSError,subprocess.SubprocessError):pass
        audio_update()
    row=Gtk.Box(spacing=8)
    for title,args in [("−5%",["set-volume","@DEFAULT_AUDIO_SINK@","5%-"]),("+5%",["set-volume","-l","1.5","@DEFAULT_AUDIO_SINK@","5%+"]),("Silencio",["set-mute","@DEFAULT_AUDIO_SINK@","toggle"])]:
        bt=Gtk.Button(label=title);bt.connect("clicked",audio_change,args);row.pack_start(bt,True,True,0)
    box.pack_start(row,False,False,0);audio_update();GLib.timeout_add_seconds(2,audio_update)
    win.show_all();Gtk.main()

def terminal():
    win,box=real_window("Grafito / Terminal")
    try:
        gi.require_version("Vte","2.91")
        from gi.repository import Vte, GLib, Pango
        term=Vte.Terminal()
        term.set_font(Pango.FontDescription("monospace 12"))
        term.set_scrollback_lines(4000)
        box.pack_start(term,True,True,0)
        term.spawn_async(Vte.PtyFlags.DEFAULT,str(Path.home()),["/usr/bin/bash","--login"],None,GLib.SpawnFlags.DEFAULT,None,None,-1,None,None,None)
        term.connect("child-exited",lambda *_:win.destroy())
        print("GRAFITO_VTE_STARTED",flush=True)
    except Exception as exc:
        label=Gtk.Label(label="Terminal VTE no disponible. No se ha iniciado un intérprete.\n"+str(exc));label.set_line_wrap(True);box.pack_start(label,True,True,0)
        print("GRAFITO_VTE_UNAVAILABLE",flush=True)
    win.show_all();Gtk.main()

def monitor():
    win,box=real_window("Grafito / Equipo")
    label=Gtk.Label();label.set_xalign(0);box.pack_start(label,True,True,0)
    prev=[];gpu=["GPU: consultando",0]
    def update():
        try:
            m={x.split(":")[0]:int(x.split()[1]) for x in Path("/proc/meminfo").read_text().splitlines() if len(x.split())>1 and x.split()[1].isdigit()}
            row=list(map(int,Path("/proc/stat").read_text().splitlines()[0].split()[1:9]))
            total=sum(row);idle=row[3]+row[4]
            cpu=0.0 if not prev or total==prev[0] else 100.*(1-(idle-prev[1])/(total-prev[0]))
            prev[:]=[total,idle]
            ram=(m["MemTotal"]-m["MemAvailable"])/1048576
            pss="no disponible"
            pid=os.environ.get("GRAFITO_COMPOSITOR_PID","")
            if pid.isdigit():
                try:
                    line=next(x for x in Path("/proc",pid,"smaps_rollup").read_text().splitlines() if x.startswith("Pss:"))
                    pss=f"{int(line.split()[1])/1024:.1f} MiB PSS"
                except (OSError,StopIteration,ValueError):pass
            if gpu[1]%5==0:
                try:
                    r=subprocess.run(["/usr/bin/nvidia-smi","--query-gpu=memory.used,memory.total,utilization.gpu","--format=csv,noheader,nounits"],capture_output=True,text=True,timeout=0.6)
                    vals=r.stdout.strip().splitlines()[0].split(",")
                    if r.returncode==0 and len(vals)==3:gpu[0]=f"VRAM: {vals[0].strip()} / {vals[1].strip()} MiB · GPU {vals[2].strip()}%"
                except (OSError,IndexError,subprocess.TimeoutExpired):gpu[0]="GPU: métrica no disponible"
            gpu[1]+=1
            label.set_text(f"CPU: {cpu:.1f}%\nRAM ocupada: {ram:.2f} / {m['MemTotal']/1048576:.2f} GiB\nGrafito: {pss}\n{gpu[0]}\nPantalla: {os.environ.get('GRAFITO_ACTUAL_MODE','?')} Hz\nKernel: {os.uname().release}\nVulkan / DRM-KMS · sesión Grafito")
        except (OSError,KeyError,ValueError):label.set_text("Telemetría no disponible")
        return True
    update();GLib.timeout_add_seconds(1,update);win.show_all();Gtk.main()

def emoji_picker():
    win,box=real_window("Grafito / Emoji y símbolos")
    label=Gtk.Label(label="Elige un símbolo. Se copia al portapapeles Wayland; vuelve a tu app y pega con Ctrl+V.")
    label.set_line_wrap(True);box.pack_start(label,False,False,0)
    grid=Gtk.Grid(row_spacing=8,column_spacing=8,column_homogeneous=True)
    clipboard=Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
    def copy(_,value):
        clipboard.set_text(value,-1)
        label.set_text("Copiado: "+value+"  ·  Alt+Tab y Ctrl+V. Mantén abierta esta ventana hasta pegar.")
    chars=["😀","😂","😎","🤔","😅","🙂","🥳","❤️","✨","🔥","💻","🎮","🎵","🚀","✅","⚠️","❌","🔒","🧠","👀","👍","👋","ñ","á","é","í","ó","ú","ü","¿","¡","→","←","∞","≠","≤"]
    for i,ch in enumerate(chars):
        b=Gtk.Button(label=ch);b.set_size_request(54,48);b.connect("clicked",copy,ch);grid.attach(b,i%6,i//6,1,1)
    box.pack_start(grid,True,True,0)
    win.show_all();Gtk.main()

def launcher(overview=False):
    win,box=real_window("Grafito / "+("Escritorios" if overview else "Aplicaciones"))
    status=Gtk.Label(label="Elige una ventana o espacio. Se ejecuta en tu sesión Grafito.")
    box.pack_start(status,False,False,0)
    def request(_,code):
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as s:
                s.sendto(bytes([code]),str(Path(os.environ["XDG_RUNTIME_DIR"])/"grafito-actions"))
            win.destroy()
        except (OSError,KeyError) as exc:status.set_text("No disponible: "+str(exc))
    items=[(f"Espacio {i+1}",0x80+i) for i in range(9)] if overview else [
        ("Terminal  ·  Super+Enter",3),("Archivos  ·  Super+E",2),("Brave  ·  Super+B",5),
        ("Editor  ·  Super+N",1),("Ajustes  ·  Super+I",4),("Equipo  ·  Super+Esc",6),("Ayuda  ·  Super+H",8),("Emoji  ·  Super+.",0x40)]
    grid=Gtk.Grid(row_spacing=10,column_spacing=10,column_homogeneous=True)
    for i,(title,code) in enumerate(items):
        bt=Gtk.Button(label=title);bt.set_size_request(145,55);bt.connect("clicked",request,code);grid.attach(bt,i%3,i//3,1,1)
    box.pack_start(grid,True,True,0)
    win.show_all();Gtk.main()
if len(sys.argv)>1:
    if sys.argv[1]=="settings": settings();sys.exit(0)
    if sys.argv[1]=="launcher":launcher();sys.exit(0)
    if sys.argv[1]=="overview":launcher(True);sys.exit(0)
    if sys.argv[1]=="terminal": terminal();sys.exit(0)
    if sys.argv[1]=="monitor": monitor();sys.exit(0)
    if sys.argv[1]=="emoji": emoji_picker();sys.exit(0)
    if sys.argv[1]=="browser-unavailable":
        win,box=real_window("Grafito / Navegador");box.pack_start(Gtk.Label(label="No hay formatos DMA-BUF importables en esta GPU."),True,True,0);win.show_all();Gtk.main();sys.exit(0)

win=Gtk.Window(title="GRAFITO • Editor Wayland")
win.set_default_size(760,450)
win.set_decorated(False)
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12);box.set_border_width(20);win.add(box)
title=Gtk.Label(label="GRAFITO   /   EDITOR NATIVO WAYLAND");title.set_xalign(0);box.pack_start(title,False,False,0)
subtitle=Gtk.Label(label="Aplicación GTK real. Haz clic en el texto y escribe.");subtitle.set_xalign(0);box.pack_start(subtitle,False,False,0)
scroll=Gtk.ScrolledWindow();box.pack_start(scroll,True,True,0);text=Gtk.TextView();text.set_wrap_mode(Gtk.WrapMode.WORD_CHAR);scroll.add(text);text.get_buffer().set_text("Hola, Eddi.\n\nEste texto pertenece a una aplicación Wayland real.\nNo es una ventana dibujada de muestra.\n\n")
if os.environ.get("GRAFITO_TEST_INPUT")=="1":
    def on_changed(_):
        print("GRAFITO_EDITOR_INPUT_PASS",flush=True)
    text.get_buffer().connect("changed",on_changed)
row=Gtk.Box(spacing=8)
for title,cb in [("Minimizar",lambda _:win.iconify()),("Maximizar / restaurar",lambda _:toggle_full(win)),("Cerrar aplicación",lambda _:win.destroy())]:
    bt=Gtk.Button(label=title);bt.connect("clicked",cb);row.pack_start(bt,True,True,0)
box.pack_start(row,False,False,0)
win.connect("destroy",Gtk.main_quit);win.show_all();text.grab_focus();print("GRAFITO_GTK_NATIVE_READY",flush=True);Gtk.main()
