#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Native GTK3 test UI. Only launched in Grafito's private QEMU session."""
import os
import pathlib
import time
import gi

gi.require_version("Gtk","3.0")
gi.require_version("Gdk","3.0")
from gi.repository import Gdk, GLib, Gtk

if os.environ.get("WAYLAND_DISPLAY") != "grafito-lab" or os.environ.get("GDK_BACKEND") != "wayland":
    raise SystemExit("private grafito-lab only")

click=False
key=False
latency=os.environ.get('GRAFITO_LATENCY')=='1'
key_count=0
paint_count=0
SAMPLES=24
css=Gtk.CssProvider()
css.load_from_data(b"""
window, #back { background-color: #111419; color: #e5edf3; }
#title { font-size: 34px; font-weight: bold; color: #e5edf3; }
#subtitle { font-size: 16px; color: #9aa8b6; }
#card { background-color: #20262e; border: 1px solid #33414e; border-radius: 14px; padding: 24px; }
#accent { font-size: 15px; font-weight: bold; color: #38d3ec; }
#status { font-size: 20px; color: #e5edf3; font-weight: 600; }
#footer { font-size: 12px; color: #9aa8b6; }
""")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
win=Gtk.Window(title="Grafito • GTK real")
win.set_decorated(False)
win.set_default_size(640,420)
win.connect("destroy",Gtk.main_quit)
root=Gtk.EventBox()
root.set_name("back")
root.set_visible_window(True)
root.set_above_child(True)
root.set_can_focus(True)
root.add_events(Gdk.EventMask.BUTTON_PRESS_MASK | Gdk.EventMask.KEY_PRESS_MASK)
win.add(root)
layout=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=18)
layout.set_margin_top(38);layout.set_margin_bottom(38)
layout.set_margin_start(44);layout.set_margin_end(44)
root.add(layout)

def label(text,name):
    x=Gtk.Label(label=text,xalign=0)
    x.set_name(name)
    return x

layout.pack_start(label("ULTRA / GRAFITO", "accent"),False,False,0)
layout.pack_start(label("Wayland • sesión de laboratorio", "title"),False,False,0)
layout.pack_start(label("Ventana GTK 3 real | Entrada y renderizado mediante el compositor Rust", "subtitle"),False,False,0)
card=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
card.set_name("card")
layout.pack_start(card,True,True,0)
card.pack_start(label("ENTRADA DE CLIENTE", "accent"),False,False,0)
pointer_label=label("Puntero: esperando clic", "status")
keyboard_label=label("Teclado: esperando tecla A", "status")
card.pack_start(pointer_label,False,False,0)
card.pack_start(keyboard_label,False,False,0)
layout.pack_end(label("GRAFITO LAB   •   GTK 3 / wl_shm / xdg-shell   •   HEADLESS QEMU", "footer"),False,False,0)

def received():
    if click and key and (not latency or key_count==SAMPLES) and not pathlib.Path("gtk-input.ok").exists():
        pathlib.Path("gtk-input.ok").write_text("GTK_POINTER_OK\nGTK_KEY_OK\n",encoding="utf-8")
        print("GTK_INPUT_OK",flush=True)

def on_button(widget,event):
    global click
    if event.button==1:
        click=True
        pointer_label.set_text("Puntero: clic izquierdo recibido ✓")
        widget.grab_focus()
        print(f"GTK_POINTER_OK {event.x:.1f} {event.y:.1f}",flush=True)
        received()
    return True

def on_key(widget,event):
    global key,key_count
    if Gdk.keyval_name(event.keyval)=="a":
        key=True
        key_count+=1
        if latency:
            print(f"GTK_LATENCY_RECV seq={key_count} ns={time.monotonic_ns()}",flush=True)
            keyboard_label.set_text(f"Teclado: muestra {key_count:02d} de {SAMPLES} recibida ✓")
            keyboard_label.queue_draw()
        else:
            keyboard_label.set_text("Teclado: tecla A recibida ✓")
        print("GTK_KEY_OK",flush=True)
        received()
    return True

def on_draw(clock):
    global paint_count
    if latency and key_count>paint_count:
        paint_count=key_count
        print(f"GTK_LATENCY_PAINT seq={paint_count} ns={time.monotonic_ns()}",flush=True)
    return False


root.connect("button-press-event",on_button)
win.connect("key-press-event",on_key)
win.show_all()
win.get_frame_clock().connect("before-paint", on_draw)
root.grab_focus()
print("GTK_WAYLAND_DISPLAY",Gdk.Display.get_default().get_name(),flush=True)
GLib.timeout_add_seconds(12 if latency else 7,lambda:(win.destroy(),False)[1])
Gtk.main()
raise SystemExit(0 if click and key and (not latency or key_count==SAMPLES and paint_count==SAMPLES) else 1)
