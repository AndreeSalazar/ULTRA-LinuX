#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""An actual GTK3 Wayland editor, bounded by the native Grafito test session."""
import os, sys, gi
from pathlib import Path
import tempfile
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk
if os.environ.get("WAYLAND_DISPLAY")!="grafito-live" or os.environ.get("GDK_BACKEND")!="wayland":
    raise SystemExit("Grafito isolated session only")
css=Gtk.CssProvider()
css.load_from_data(b"window {background:#131821;color:#e9eef5;} textview text {background:#19212c;color:#e9eef5; font: 16px monospace;} label {color:#e9eef5;} button {background:#273743;color:#e9eef5;}")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
def toggle_full(win):
    state=win.get_window().get_state() if win.get_window() else 0
    if state & Gdk.WindowState.FULLSCREEN: win.unfullscreen()
    else: win.fullscreen()

def real_window(title):
    win=Gtk.Window(title=title)
    win.set_default_size(800,500)
    win.set_decorated(False)
    box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=10)
    box.set_border_width(16); win.add(box)
    header=Gtk.Box(spacing=8)
    name=Gtk.Label(label=title); name.set_xalign(0)
    header.pack_start(name,True,True,0)
    for label, cb in [("Minimizar",lambda _:win.iconify()),("Maximizar / restaurar",lambda _:toggle_full(win)),("Cerrar",lambda _:win.destroy())]:
        button=Gtk.Button(label=label);button.connect("clicked",cb);header.pack_start(button,False,False,0)
    box.pack_start(header,False,False,0)
    win.connect("destroy",Gtk.main_quit)
    return win,box

def settings():
    win,box=real_window("Grafito / Configuración")
    actual=os.environ.get("GRAFITO_ACTUAL_MODE","No disponible")
    modes=list(dict.fromkeys(os.environ.get("GRAFITO_AVAILABLE_MODES","").split(",")))
    label=Gtk.Label(label="Pantalla física: "+actual+" Hz  ·  Vulkan / DRM-KMS");label.set_xalign(0);box.pack_start(label,False,False,0)
    label=Gtk.Label(label="El escritorio usa un lienzo lógico de 1280 × 720. Selecciona un modo para la próxima sesión.");label.set_line_wrap(True);label.set_xalign(0);box.pack_start(label,False,False,0)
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

if len(sys.argv)>1:
    if sys.argv[1]=="settings": settings();sys.exit(0)
    if sys.argv[1]=="terminal": terminal();sys.exit(0)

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
