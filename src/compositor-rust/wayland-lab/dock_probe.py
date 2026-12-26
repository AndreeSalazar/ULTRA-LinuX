#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real GTK Wayland dock task lifecycle; synthetic temporary test only."""
import os
from pathlib import Path
import gi
from gi.repository import GLib
GLib.set_prgname("grafito-editor")
gi.require_version("Gtk","3.0")
from gi.repository import Gtk
assert os.environ["WAYLAND_DISPLAY"]=="grafito-live"
win=Gtk.Window(title="GRAFITO • Editor Wayland")
win.set_default_size(480,320)
win.add(Gtk.Label(label="Dock protocol test"))
win.connect("destroy",Gtk.main_quit)
win.show_all()
def minimize_on_request():
    if Path("minimize.ok").exists():
        win.iconify()
        return False
    return True
GLib.timeout_add(50,minimize_on_request)
Gtk.main()
