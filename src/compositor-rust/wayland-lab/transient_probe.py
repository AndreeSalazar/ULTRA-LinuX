#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Private fixture: real GTK xdg_toplevel parent/child (not xdg_popup)."""
import os
import sys
from pathlib import Path
import gi
gi.require_version("Gtk","3.0")
from gi.repository import Gtk,GLib
if os.environ.get("GRAFITO_TEST_INPUT")!="1" or os.environ.get("WAYLAND_DISPLAY")!="grafito-live":
    raise SystemExit("private fixture only")
parent=Gtk.Window(title="Grafito parent")
parent.add(Gtk.Label(label="Fullscreen parent"))
parent.show_all()
if len(sys.argv)>1 and sys.argv[1]=="maximize":parent.maximize()
else:parent.fullscreen()
child=None
other=None
def tick():
    global child,other
    if child is None and Path("open.ok").exists():
        other=Gtk.Window(title="Unrelated window")
        other.add(Gtk.Label(label="Must remain hidden"))
        other.show_all()
        child=Gtk.Window(title="Transient dialog",transient_for=parent,modal=True)
        child.set_default_size(600,380)
        child.add(Gtk.Label(label="Dialog above fullscreen parent"))
        child.show_all()
    if child is not None and Path("close.ok").exists():
        child.destroy()
        Path("close.ok").unlink()
        Path("open.ok").unlink()
        child=None
    return True
GLib.timeout_add(30,tick)
Gtk.main()
