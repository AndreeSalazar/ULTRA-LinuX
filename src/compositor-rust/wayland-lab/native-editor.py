#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""An actual GTK3 Wayland editor, bounded by the native Grafito test session."""
import os, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk
if os.environ.get("WAYLAND_DISPLAY")!="grafito-live" or os.environ.get("GDK_BACKEND")!="wayland":
    raise SystemExit("Grafito isolated session only")
css=Gtk.CssProvider()
css.load_from_data(b"window {background:#131821;color:#e9eef5;} textview text {background:#19212c;color:#e9eef5; font: 16px monospace;} label {color:#e9eef5;} button {background:#273743;color:#e9eef5;}")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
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
close=Gtk.Button(label="Cerrar aplicación");close.connect("clicked",lambda _:win.destroy());box.pack_start(close,False,False,0)
win.connect("destroy",Gtk.main_quit);win.show_all();text.grab_focus();print("GRAFITO_GTK_NATIVE_READY",flush=True);Gtk.main()
