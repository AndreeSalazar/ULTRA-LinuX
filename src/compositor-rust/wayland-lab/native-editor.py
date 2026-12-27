#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""An actual GTK3 Wayland editor, bounded by the native Grafito test session."""
import json
import os, sys, gi, subprocess, socket
from gi.repository import GLib
if len(sys.argv)>1 and sys.argv[1] in ("settings","control","emoji","monitor","launcher","overview","games","terminal","browser-unavailable"):
    GLib.set_prgname("grafito-"+sys.argv[1])
else:
    GLib.set_prgname("grafito-editor")
from pathlib import Path
import tempfile
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk, Gio, Pango, GdkPixbuf, GObject
if os.environ.get("WAYLAND_DISPLAY")!="grafito-live" or os.environ.get("GDK_BACKEND")!="wayland":
    raise SystemExit("Grafito isolated session only")
css=Gtk.CssProvider()
css.load_from_data(b"""
window, .background {background:#10151d;color:#e9eef5;font-family:sans-serif;font-size:14px;}
window.grafito-native {background:#0d111a;}
.grafito-titlebar {padding:7px 12px;background-image:linear-gradient(to right,#1c2636,#151b29);border:1px solid #303d50;border-radius:13px;}
.grafito-titlebar label {font-size:14px;font-weight:700;color:#e9f3fc;}
.grafito-section-title {font-size:22px;font-weight:700;}
.grafito-control-value {font-size:22px;font-weight:600;color:#c8e5f2;}
.grafito-control-head {padding:5px 4px 12px;border-bottom:1px solid #394555;}
.grafito-control-card {padding:12px;background:#202a37;border:1px solid #3b4b5c;border-radius:8px;}
.grafito-control-card button {padding:6px 9px;}
.grafito-control-card .grafito-kicker {letter-spacing:1px;}
.grafito-control-head .grafito-section-title {font-size:24px;font-weight:600;}
.grafito-kicker {color:#82dce5;font-size:12px;font-weight:bold;}
.grafito-muted {color:#a7b5c8;font-size:13px;}
.grafito-hero {background-image:linear-gradient(to bottom right,#1c3540,#23243a);border:1px solid #3d5269;border-radius:18px;padding:15px;}
.grafito-hero label {font-size:15px;font-weight:600;}
.grafito-section {padding:12px;background:#151c29;border:1px solid #303b4c;border-radius:15px;}
.grafito-tile {padding:9px 12px;}
.grafito-tile label {font-weight:600;}
textview text {background:#101722;color:#e9eef5;font-size:16px;font-family:"JetBrains Mono","Noto Color Emoji",monospace;}
textview {border:1px solid #303b4c;border-radius:10px;}
label {color:#e9eef5;}
button {background-image:none;background:#252d37;border:1px solid #38424f;border-radius:9px;color:#e9eef5;box-shadow:none;text-shadow:none;}
button:hover {background:#30414c;border-color:#527e88;}
button:focus {border-color:#79d4df;}
button:disabled {opacity:.48;}
button.grafito-window-close {background:#38242c;color:#ffbdc2;}
button.grafito-window-close:hover {background:#58323b;border-color:#a35f6a;}
entry,searchentry {background:#111824;color:#e9eef5;border:1px solid #354359;border-radius:10px;padding:8px;box-shadow:none;}
entry:focus,searchentry:focus {border-color:#7bd7e1;}
scrollbar slider {background:#43536a;border:0;border-radius:7px;min-width:7px;min-height:7px;}
scrollbar slider:hover {background:#687f9a;}
scrollbar trough {background:#111722;}
tooltip {background:#202b3b;color:#f0f6ff;border-radius:8px;border:1px solid #46556b;}
window.grafito-native.grafito-fluent-native {background:#202124;}
.grafito-fluent-native .grafito-titlebar {background:#202124;border:0;border-bottom:1px solid #343537;border-radius:0;}
.grafito-fluent-native .grafito-titlebar label {font-weight:600;color:#f1f1f2;}
.grafito-fluent-native .grafito-hero {background:#2d3034;border:1px solid #414348;border-radius:8px;padding:12px;}
.grafito-fluent-native .grafito-section {background:#292a2d;border:1px solid #3c3e42;border-radius:8px;padding:10px;}
.grafito-fluent-native .grafito-tile {background:#333538;border-color:#414348;border-radius:6px;}
.grafito-fluent-native .grafito-tile:hover {background:#3e444a;border-color:#72d2ed;}
.grafito-fluent-native .grafito-pinned {background:#292a2d;border-color:#35373a;border-radius:7px;}
.grafito-fluent-native .grafito-pinned:hover {background:#3c4146;border-color:#657c85;}
.grafito-fluent-native button {background:#38393d;border-color:#4b4d51;border-radius:5px;}
.grafito-fluent-native button:hover {background:#44474b;border-color:#72d2ed;}
.grafito-fluent-native button.grafito-window-close {background:#27282b;color:#f1f1f2;border-color:transparent;}
.grafito-fluent-native button.grafito-window-close:hover {background:#a52739;color:white;}
.grafito-fluent-native entry {background:#303134;border-color:#494b50;border-radius:6px;}
.grafito-fluent-native textview text {background:#232428;color:#f1f1f2;}
window.grafito-native.grafito-nacar-native {background-image:linear-gradient(125deg,#202735,#141b26 56%,#252737);}
.grafito-nacar-native .grafito-menu-title {font-size:26px;font-weight:700;color:#eff3fc;}
.grafito-nacar-native .grafito-menu-head {padding:5px 4px 12px;border-bottom:1px solid #394555;}
.grafito-nacar-native .grafito-menu-section {padding:12px;background:#202a37;border:1px solid #3a485a;border-radius:9px;}
.grafito-nacar-native .grafito-menu-section .grafito-pinned {background:#263340;border:1px solid #37495b;border-radius:8px;padding:8px;}
.grafito-nacar-native .grafito-menu-section .grafito-pinned:hover {background:#34495c;border-color:#7898b0;}
.grafito-nacar-native .grafito-menu-section .grafito-tile:not(.grafito-pinned) {background:#26313e;border:1px solid #374656;border-radius:7px;padding:7px;}
.grafito-nacar-native .grafito-menu-section .grafito-tile:not(.grafito-pinned):hover {background:#344456;border-color:#65849b;}
.grafito-nacar-native .grafito-menu-section .grafito-tile label {font-size:13px;font-weight:600;}
.grafito-nacar-native .grafito-menu-section .grafito-tile label.grafito-muted {font-size:11px;font-weight:400;}
.grafito-nacar-native .grafito-emoji-status {padding:7px;border-bottom:1px solid #394555;}
.grafito-nacar-native .grafito-emoji-tile {background:#26313e;border:1px solid #374656;border-radius:8px;}
.grafito-nacar-native .grafito-emoji-tile:hover {background:#394c60;border-color:#7395a9;}
.grafito-nacar-native .grafito-titlebar {background:transparent;border:0;border-radius:0;padding:5px 6px;}
.grafito-nacar-native .grafito-titlebar label {font-size:15px;font-weight:600;color:#ecedf6;}
.grafito-nacar-native .grafito-hero {background-image:linear-gradient(125deg,#293847,#232739 64%,#343146);border:1px solid #535f72;border-radius:19px;padding:17px;}
.grafito-nacar-native .grafito-section {background:#202633;border:1px solid #343e4f;border-radius:17px;padding:12px;}
.grafito-nacar-native .grafito-tile {background-image:linear-gradient(to bottom,#343e4f,#252b39);border-color:#4a5669;border-radius:13px;}
.grafito-nacar-native .grafito-tile:hover {background:#3b465b;border-color:#8098bd;}
.grafito-nacar-native .grafito-pinned {background-image:linear-gradient(to bottom,#394557,#272e3d);border-color:#4b5b71;border-radius:16px;}
.grafito-nacar-native button {background-image:linear-gradient(to bottom,#3b4555,#2b3443);border:1px solid #515e72;border-radius:10px;padding:7px 12px;}
.grafito-nacar-native button:hover {background:#45556c;border-color:#899fb8;}
.grafito-nacar-native entry,.grafito-nacar-native searchentry {background:#232a37;border-color:#4c586b;border-radius:13px;padding:9px;}
.grafito-nacar-native textview text {background:#19202b;color:#e6eaf5;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-close {background:#ed8388;color:#401d25;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-min {background:#e8bd73;color:#4a381c;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-max {background:#91d2ad;color:#254734;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-close:hover {background:#ff9c9f;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-min:hover {background:#ffdb92;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-max:hover {background:#b1edc5;}
.grafito-nacar-native .grafito-titlebar button.grafito-control-close:focus,
.grafito-nacar-native .grafito-titlebar button.grafito-control-min:focus,
.grafito-nacar-native .grafito-titlebar button.grafito-control-max:focus {border:1px solid #edf5ff;}
""")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
def grafito_initial_style():
    test=os.environ.get("GRAFITO_TEST_SETTINGS_STYLE") if os.environ.get("GRAFITO_TEST_INPUT")=="1" else None
    if test in ("onix","eclipse","fluent","nacar"):return test
    try:
        path=Path.home()/".config/grafito-settings-style"
        if path.is_file() and not path.is_symlink() and path.stat().st_size<=32:
            value=path.read_text().strip()
            if value in ("onix","eclipse","fluent","nacar"):return value
    except (OSError,UnicodeError):pass
    return "nacar"
def apply_native_style(win):
    context=win.get_style_context()
    style=grafito_initial_style()
    if style=="fluent":context.add_class("grafito-fluent-native")
    if style=="nacar":context.add_class("grafito-nacar-native")

def toggle_full(win):
    state=win.get_window().get_state() if win.get_window() else 0
    if state & Gdk.WindowState.MAXIMIZED: win.unmaximize()
    else: win.maximize()

def real_window(title):
    win=Gtk.Window(title=title)
    win.set_default_size(800,500)
    win.get_style_context().add_class("grafito-native");apply_native_style(win)
    win.set_decorated(False)
    box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=10)
    box.set_border_width(16); win.add(box)
    header=Gtk.Box(spacing=8);header.get_style_context().add_class("grafito-titlebar")
    name=Gtk.Label(label=title); name.set_xalign(0)
    header.pack_start(name,True,True,0)
    controls=[]
    for role,label,tip,cb in [("min","−","Minimizar",lambda _:win.iconify()),("max","□","Maximizar / restaurar",lambda _:toggle_full(win)),("close","×","Cerrar",lambda _:win.destroy())]:
        button=Gtk.Button(label=label);button.set_tooltip_text(tip);button.set_size_request(36,32);button.connect("clicked",cb);header.pack_start(button,False,False,0)
        button.get_style_context().add_class("grafito-control-"+role)
        if role=="close":button.get_style_context().add_class("grafito-window-close")
        controls.append(button)
    def restyle_header(style):
        if style=="nacar":
            for index,button in enumerate((controls[2],controls[0],controls[1])):
                header.reorder_child(button,index);button.set_size_request(23,23)
            header.reorder_child(name,3);name.set_xalign(.5)
        else:
            header.reorder_child(name,0);name.set_xalign(0)
            for index,button in enumerate(controls,1):header.reorder_child(button,index);button.set_size_request(36,32)
    header.grafito_name=name;header.grafito_restyle=restyle_header
    restyle_header(grafito_initial_style())
    box.pack_start(header,False,False,0)
    win.connect("destroy",Gtk.main_quit)
    return win,box

GRAFITO_SOUND_EVENTS={
    "inicio":"Inicio","menu":"Menú","ventana-abrir":"Abrir ventana","ventana-cerrar":"Cerrar ventana",
    "escritorio":"Cambiar espacio","aviso":"Notificación","captura":"Captura","critico":"Alerta importante",
    "volumen":"Volumen","portapapeles":"Portapapeles","juego":"Entrar al juego","juego-salir":"Salir del juego",
    "proceso":"Proceso cerrado","error":"Error",
}
def grafito_preview_command(style,event,root=Path("/etc/ultra")):
    """A preview is explicit, fixed-path, bounded and never alters system gain."""
    if style not in ("onix","clasico") or event not in GRAFITO_SOUND_EVENTS:return None
    asset=root/("sonido-"+("onix-" if style=="onix" else "")+event+".wav")
    if asset.is_symlink() or not asset.is_file():return None
    return ["/usr/bin/timeout","-k","1s","2s","/usr/bin/pw-play","--volume=0.15",str(asset)]

class InlineChoice(Gtk.Box):
    """Expandable in-window selector, independent of compositor xdg_popup support."""
    __gsignals__={"changed":(GObject.SignalFlags.RUN_FIRST,None,())}
    def __init__(self):
        super().__init__(orientation=Gtk.Orientation.VERTICAL,spacing=5)
        self.items=[];self.buttons={};self.active=None;self.expanded=False
        self.header=Gtk.Button(label="Seleccionar…  ▾");self.header.set_hexpand(True)
        self.header.connect("clicked",self.toggle)
        self.pack_start(self.header,False,False,0)
        self.revealer=Gtk.Revealer();self.revealer.set_transition_type(Gtk.RevealerTransitionType.NONE)
        self.listbox=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=4)
        self.list_scroll=Gtk.ScrolledWindow();self.list_scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
        self.list_scroll.add(self.listbox);self.revealer.add(self.list_scroll)
        self.pack_start(self.revealer,False,False,0)
    def toggle(self,_):
        self.expanded=not self.expanded and bool(self.items)
        self.revealer.set_reveal_child(self.expanded);self.update_header()
    def update_header(self):
        title=next((title for ident,title in self.items if ident==self.active),"Seleccionar…")
        self.header.set_label(title+("  ▴" if self.expanded else "  ▾"))
        for ident,b in self.buttons.items():
            if ident==self.active:b.get_style_context().add_class("gs-selected")
            else:b.get_style_context().remove_class("gs-selected")
    def append(self,ident,title):
        if ident in self.buttons:return
        self.items.append((ident,title))
        b=Gtk.Button(label=title);b.get_child().set_line_wrap(True)
        b.connect("clicked",self.chosen,ident);self.listbox.pack_start(b,False,False,0)
        self.buttons[ident]=b;b.show_all()
        self.list_scroll.set_size_request(-1,min(176,36*len(self.items)+6))
    def chosen(self,_,ident):
        self.expanded=False;self.revealer.set_reveal_child(False)
        self.set_active_id(ident);self.update_header()
        self.header.grab_focus()
    def get_active_id(self):return self.active
    def set_active_id(self,ident):
        if ident not in self.buttons:return False
        changed=self.active!=ident;self.active=ident;self.update_header()
        if changed:self.emit("changed")
        return True
    def set_active(self,index):
        if 0<=index<len(self.items):return self.set_active_id(self.items[index][0])
        changed=self.active is not None;self.active=None;self.update_header()
        if changed:self.emit("changed")
    def remove_all(self):
        for b in self.listbox.get_children():b.destroy()
        self.items=[];self.buttons={};self.active=None;self.expanded=False
        self.revealer.set_reveal_child(False);self.update_header()
    def replace(self,items,selected=None):
        if self.items!=items:
            self.remove_all()
            for ident,title in items:self.append(ident,title)
        if selected in self.buttons:self.set_active_id(selected)
        else:self.set_active(-1)

def earth_svg():
    """Brave's Internet shortcut uses our Atlantic view even with a theme installed."""
    return """<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40">
    <defs><linearGradient id="sea" x2="0" y2="1"><stop stop-color="#23c9ff"/><stop offset="1" stop-color="#0d43b9"/></linearGradient>
    <linearGradient id="land" x2="1" y2="1"><stop stop-color="#d4ec73"/><stop offset="1" stop-color="#43cf90"/></linearGradient></defs>
    <circle cx="20" cy="20" r="18" fill="url(#sea)" stroke="#bceaff" stroke-width="1.6"/>
    <path fill="url(#land)" d="M4 16Q6 9 12 6L14 9 18 10 16 13 12 15 10 19 13 22 8 20ZM11 21L16 22 21 25 17 30 13 35 13 30 10 26ZM23 18L27 14 35 17 33 20 35 23 28 33 26 25 22 23ZM23 13L27 6 32 9 35 14 29 12Z"/>
    <path d="M15 5L23 4 18 10Z M18 33L24 31" stroke="#fff" stroke-linecap="round" fill="white"/></svg>"""

def display_svg(ratio=16/9):
    """Fit the current display aspect inside one static Prisma illustration."""
    ratio=max(.4,min(4.,ratio))
    w=min(230.,116.*ratio)
    h=w/ratio
    x=(250-w)/2
    y=(120-h)/2
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="250" height="145" viewBox="0 0 250 145">
    <defs>
    <linearGradient id="sky" x2="1" y2="1"><stop stop-color="#273871"/><stop offset=".5" stop-color="#ff8882"/><stop offset="1" stop-color="#ffe6ab"/></linearGradient>
    <linearGradient id="hill" x2="1" y2=".6"><stop stop-color="#813ad8"/><stop offset="1" stop-color="#ffc9ff"/></linearGradient>
    <linearGradient id="water" x2=".25" y2="1"><stop stop-color="#62ecff"/><stop offset="1" stop-color="#1a46b6"/></linearGradient>
    <linearGradient id="foot"><stop stop-color="#95a5c3"/><stop offset=".46" stop-color="#f6f9ff"/><stop offset="1" stop-color="#8694ae"/></linearGradient>
    <clipPath id="screen"><rect width="230" height="116" rx="6"/></clipPath></defs>
    <path d="M116 {y+h}H134L137 {y+h+17}H113Z" fill="url(#foot)"/>
    <rect x="101" y="{y+h+16}" width="48" height="3.5" rx="1.75" fill="url(#foot)"/>
    <rect x="{x-3}" y="{y-1}" width="{w+6}" height="{h+6}" rx="8" fill="#080c17" stroke="#a5b5d1"/>
    <g transform="translate({x} {y+2}) scale({w/230} {h/116})" clip-path="url(#screen)">
    <rect width="230" height="116" fill="url(#sky)"/>
    <path d="M0 39C92 5 145 108 230 19V116H0Z" fill="#e8befa"/>
    <path d="M0 24C72 28 96 89 230 44V116H0Z" fill="url(#hill)"/>
    <path d="M0 75C92 116 153 41 230 57V116H0Z" fill="#7353e4"/>
    <path d="M0 48C72 48 128 124 230 60V116H0Z" fill="url(#water)"/>
    <path d="M0 66C93 84 120 127 230 87V116H0Z" fill="#113078"/>
    <path d="M0 111C74 109 151 85 230 80V116H0Z" fill="#0c1a47" opacity=".78"/>
    <rect width="230" height="6" fill="#0a1031" opacity=".7"/>
    <rect x="77" y="101" width="76" height="11" rx="5" fill="#edf7ff" opacity=".32"/>
    {''.join(f'<rect x="{81+10*i}" y="103" width="7" height="7" rx="2" fill="{c}"/>' for i,c in enumerate(("#88efdb","#f8f7ff","#74bdff","#ffcd65","#c29aff","#69edb8","#fff")))}
    </g></svg>"""

def setting_sample(key):
    """Small style or accent samples. The text buttons remain accessible."""
    palettes={"nacar":("#273156","#6599ff","#97ddff"),"fluent":("#29292b","#465362","#74d2ee"),
              "onix":("#0b111f","#214e60","#66e2ce"),"eclipse":("#171224","#473667","#c399ff")}
    if key in palettes:
        bg,panel,accent=palettes[key]
        body=f'<rect x="1" y="1" width="64" height="36" rx="7" fill="{bg}" stroke="#aebcdc" stroke-opacity=".48"/><rect x="5" y="5" width="18" height="28" rx="4" fill="{panel}"/><path d="M9 12H19M30 13H55" stroke="{accent}" stroke-width="4" stroke-linecap="round"/><path d="M30 21H49M30 27H40" stroke="#ebf2ff" stroke-opacity=".64" stroke-width="2" stroke-linecap="round"/>'
        w,h=66,38
    else:
        color=("#75ddce","#8bbef0","#b7a0e8","#e5b979","#f27475")[int(key)]
        body=f'<circle cx="11" cy="11" r="9" fill="{color}" stroke="#ffffff" stroke-opacity=".56"/>'
        w,h=22,22
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>'

def settings():
    import re, threading, queue, math
    win,outer=real_window("Grafito / Configuración")
    getattr(outer.get_children()[0],"grafito_name",outer.get_children()[0].get_children()[0]).set_text("Grafito / Configuración")
    win.set_default_size(1024,744)
    win.get_style_context().add_class("grafito-settings")
    outer.get_children()[0].get_style_context().add_class("gs-titlebar")
    theme=Gtk.CssProvider()
    theme.load_from_data(b"""
    window.grafito-settings {background:#090c14;color:#eef3fa;font-family:sans-serif;font-size:15px;}
    .grafito-settings viewport,.grafito-settings scrolledwindow {background:#090c14;}
    .grafito-settings label {color:#e9eef6;}
    .grafito-settings .gs-titlebar {padding:7px 14px;background-image:linear-gradient(to right,#161d2b,#111523);border:1px solid #273342;border-radius:15px;}
    .grafito-settings .gs-titlebar label {font-weight:700;font-size:14px;}
    .grafito-settings .gs-heading {font-size:32px;font-weight:700;}
    .grafito-settings .gs-kicker {color:#68d4dc;font-size:11px;font-weight:700;}
    .grafito-settings .gs-muted {color:#a4b1c0;font-size:13px;}
    .grafito-settings .gs-card {background-image:linear-gradient(to bottom right,#181f2d,#121825);border:1px solid #2b3448;border-radius:22px;padding:18px;}
    .grafito-settings .gs-hero {background-image:linear-gradient(to bottom right,#1b3440,#20243a 58%,#18192b);border:1px solid #415d73;border-radius:24px;padding:20px;}
    .grafito-settings .gs-hero-value {font-size:30px;font-weight:700;color:#bcf7ff;}
    .grafito-settings .gs-subtle {color:#a99bdf;font-size:12px;font-weight:700;}
    .grafito-settings .gs-nav-heading {font-size:26px;font-weight:700;color:#eef1ff;}
    .grafito-settings .gs-micro {font-size:10px;font-weight:700;color:#9aaec3;}
    .grafito-settings .gs-section {font-weight:700;font-size:17px;}
    .grafito-settings button {background-image:none;background:#232c37;color:#edf5fa;border:1px solid #384758;border-radius:8px;padding:7px 12px;box-shadow:none;text-shadow:none;}
    .grafito-settings button:hover {background:#314555;border-color:#6599a7;}
    .grafito-settings button.gs-selected,.grafito-settings button.gs-primary {background-image:linear-gradient(to bottom right,#274e58,#2b3a55);border-color:#5a8c9b;color:#f5ffff;}
    .grafito-settings button.grafito-window-close {background:#38242c;color:#ffbdc2;border-color:#5b3943;}
    .grafito-settings button.grafito-window-close:hover {background:#58323b;}
    .grafito-settings button.gs-selected label,.grafito-settings button.gs-primary label {color:#f5ffff;font-weight:700;}
    .grafito-settings button:disabled {opacity:.42;}
    .grafito-settings .gs-nav {background-image:linear-gradient(to bottom,#181c30,#121925 58%,#101622);border:1px solid #303c56;border-radius:22px;padding:12px;}
    .grafito-settings .gs-nav button {background:transparent;border-color:transparent;padding:9px 8px;border-radius:13px;}
    .grafito-settings .gs-chip {color:#91d9e0;font-size:12px;font-weight:700;background:#152d36;border:1px solid #284b57;border-radius:10px;padding:8px;}
    .grafito-settings .gs-mini-value {font-size:16px;font-weight:700;color:#b5f4fb;}
    .grafito-settings .gs-critical {background:#332631;border-color:#754256;color:#ffddbd;}
    .grafito-settings .gs-critical:hover {background:#503344;border-color:#bb7d8a;}
    .grafito-settings .gs-row {background:#11202e;border:1px solid #294054;border-radius:10px;padding:10px;}
    .grafito-settings .gs-nav button label {font-weight:600;}
    .grafito-settings .gs-nav button.gs-selected {background-image:linear-gradient(to right,#234653,#222d43);border-color:#47777f;}
    .grafito-settings .gs-nav button label {color:#c8d4e3;}
    .grafito-settings .gs-nav button.gs-selected label {color:#c7fbff;}
    .grafito-settings scale trough {background:#0f141b;border:1px solid #394657;min-height:6px;border-radius:5px;}
    .grafito-settings scale highlight {background:#5bd2d9;border:0;border-radius:5px;}
    .grafito-settings scale slider {background:#e0f9ff;border:1px solid #7adbe2;box-shadow:none;}
    .grafito-settings .gs-warning {color:#ffd398;font-size:13px;}
    .grafito-settings .gs-value {font-size:26px;font-weight:700;color:#b5f4fb;}
    window.grafito-settings.grafito-eclipse,.grafito-eclipse viewport,.grafito-eclipse scrolledwindow {background:#0c0b12;}
    .grafito-eclipse .gs-titlebar {background:#13111e;border:0;border-bottom:1px solid #383143;border-radius:12px;padding:7px 14px;}
    .grafito-eclipse .gs-nav {background-image:linear-gradient(to bottom right,#201b30,#10111b 66%,#10121a);border:0;border-radius:26px;padding:14px 10px;}
    .grafito-eclipse .gs-nav button {padding:9px 8px;border-radius:18px;}
    .grafito-eclipse .gs-nav button.gs-selected {background-image:linear-gradient(to right,#382d59,#273047);border:0;}
    .grafito-eclipse .gs-heading {font-size:34px;color:#f0e9ff;}
    .grafito-eclipse .gs-card {background-image:linear-gradient(to bottom,#171522,#12111a);border:0;border-top:1px solid #302a40;border-radius:16px;padding:16px 18px;}
    .grafito-eclipse .gs-hero {background-image:linear-gradient(to bottom right,#161424,#29203d 58%,#132c34);border:1px solid #403751;border-radius:28px;padding:22px;}
    .grafito-eclipse .gs-hero-value {color:#f3e9ff;font-size:34px;}
    .grafito-eclipse .gs-value {color:#9be9ee;}
    .grafito-eclipse .gs-kicker {color:#a89de7;}
    .grafito-eclipse .gs-chip {color:#b8b0ed;background:#241d38;border:0;border-radius:14px;}
    .grafito-eclipse button {background:#211e2d;border:0;border-radius:15px;padding:8px 14px;}
    .grafito-eclipse button:hover {background:#392e50;border-color:transparent;}
    .grafito-eclipse button.gs-selected,.grafito-eclipse button.gs-primary {background-image:linear-gradient(to right,#383456,#275364);border:0;}
    .grafito-eclipse button.grafito-window-close {background:#3b2638;color:#ffbec9;}
    .grafito-eclipse scale trough {background:#221d32;border:0;min-height:8px;}
    .grafito-eclipse scale highlight {background-image:linear-gradient(to right,#a891eb,#70e0e9);}
    .grafito-eclipse scale slider {background:#eff0ff;border:1px solid #a8a6d8;}

    .grafito-fluent window,.grafito-fluent viewport,.grafito-fluent scrolledwindow {background:#202124;}
    window.grafito-settings.grafito-fluent {background:#202124;color:#f3f3f4;font-family:sans-serif;font-size:14px;}
    .grafito-fluent label {color:#f1f1f2;}
    .grafito-fluent .gs-home-tile {background:#292b2f;border:1px solid #404347;border-radius:8px;padding:12px;}
    .grafito-fluent .gs-home-tile:hover {background:#353b40;border-color:#709eae;}
    .grafito-fluent .gs-home-tile label {font-weight:500;}
    .grafito-fluent .gs-home-tile .gs-section {font-weight:700;font-size:15px;}
    .grafito-fluent .gs-home-tile .gs-muted {font-size:12px;color:#b7bec6;}
    .grafito-fluent .gs-home-tile .gs-kicker {font-size:19px;color:#99c9db;}

    .grafito-fluent .gs-titlebar {background:#202124;border:0;border-bottom:1px solid #343537;border-radius:0;padding:5px 11px;}
    .grafito-fluent .gs-nav {background:#202124;border:0;border-radius:0;padding:8px;}
    .grafito-fluent .gs-nav-heading {color:#f5f5f6;font-size:22px;}
    .grafito-fluent .gs-nav button {background:transparent;border:1px solid transparent;border-radius:6px;padding:7px 9px;}
    .grafito-fluent .gs-nav button label {font-weight:500;color:#e4e4e6;}
    .grafito-fluent .gs-nav button.gs-selected {background:#333538;border-color:#333538;border-left:3px solid #72d2ed;}
    .grafito-fluent .gs-nav button.gs-selected label {color:#fff;font-weight:700;}
    .grafito-fluent .gs-heading {font-size:33px;font-weight:700;color:#f4f4f5;}
    .grafito-fluent .gs-kicker {font-size:11px;font-weight:700;color:#83cde4;}
    .grafito-fluent .gs-muted {color:#b6b8be;font-size:13px;}
    .grafito-fluent .gs-card {background:#2b2c2f;border:1px solid #3b3c40;border-radius:8px;padding:14px 16px;}
    .grafito-fluent .gs-hero {background-image:linear-gradient(to bottom right,#2e3239,#292a2d);border:1px solid #414247;border-radius:11px;padding:16px;}
    .grafito-fluent .gs-hero-value,.grafito-fluent .gs-value,.grafito-fluent .gs-mini-value {color:#d6eff8;}
    .grafito-fluent .gs-section {font-size:16px;font-weight:700;}
    .grafito-fluent .gs-chip {color:#d4e5ea;background:#303438;border:1px solid #41474d;border-radius:5px;padding:7px;}
    .grafito-fluent .gs-row {background:#303134;border:1px solid #404145;border-radius:6px;padding:10px;}
    .grafito-fluent button {background:#38393d;color:#f3f3f4;border:1px solid #4b4d51;border-radius:5px;padding:7px 11px;}
    .grafito-fluent button:hover {background:#44474b;border-color:#62696e;}
    .grafito-fluent button.gs-selected,.grafito-fluent button.gs-primary {background:#72d2ed;color:#11262d;border-color:#72d2ed;}
    .grafito-fluent button.gs-selected label,.grafito-fluent button.gs-primary label {color:#11262d;font-weight:700;}
    .grafito-fluent button.grafito-window-close {background:#27282b;color:#f1f1f2;border-color:transparent;}
    .grafito-fluent button.grafito-window-close:hover {background:#a52739;color:white;}
    .grafito-fluent scale trough {background:#45474c;border:0;min-height:5px;border-radius:4px;}
    .grafito-fluent scale highlight {background:#72d2ed;border:0;border-radius:4px;}
    .grafito-fluent scale slider {background:#e6e6e6;border:3px solid #62676b;box-shadow:none;}
    .grafito-fluent entry {background:#303134;border-color:#494b50;border-radius:6px;padding:7px;}
    .grafito-fluent .gs-warning {color:#efc687;}
    window.grafito-settings.grafito-nacar {background-image:linear-gradient(125deg,#202735,#141b26 56%,#252737);color:#eef2fa;font-family:sans-serif;font-size:14px;}
    .grafito-nacar viewport,.grafito-nacar scrolledwindow {background:transparent;}
    .grafito-nacar .gs-desktop-top {padding:0 0 7px;border-bottom:1px solid #354050;}
    .grafito-nacar .gs-home-label {font-size:16px;font-weight:600;color:#e8edf7;}
    .grafito-nacar .gs-home-description {font-size:13px;color:#a9b5c6;}
    .grafito-nacar .gs-home-arrow {font-size:21px;color:#8ca9c2;}
    .grafito-nacar .gs-sidebar-group {font-size:10px;letter-spacing:1px;color:#a1afc3;font-weight:700;padding:8px 0 2px;}
    .grafito-nacar .gs-system-device {background:#232d3a;border:1px solid #3d4b5c;border-radius:12px;padding:12px;}
    .grafito-nacar .gs-system-device .gs-hero-value {font-size:25px;}
    .grafito-settings .gs-home-description {font-size:13px;}
    .grafito-settings .gs-home-arrow {font-size:20px;}
    .grafito-settings .gs-sidebar-group {font-size:11px;color:#9cacc0;font-weight:600;padding:5px 0;}
    .grafito-nacar .gs-titlebar {background:transparent;border:0;border-bottom:1px solid #3b4354;border-radius:0;padding:3px 5px 7px;}
    .grafito-nacar .gs-titlebar label {font-size:15px;font-weight:600;color:#eff2f9;}
    .grafito-nacar .gs-nav {background:#1e2733;border:1px solid #354253;border-radius:10px;padding:10px;}
    .grafito-nacar .gs-nav-heading {font-size:22px;letter-spacing:1px;color:#f0f2ff;}
    .grafito-nacar .gs-nav button {background:transparent;border:1px solid transparent;border-radius:6px;padding:3px 6px;}
    .grafito-nacar .gs-nav button label {color:#dce4f1;font-weight:500;}
    .grafito-nacar .gs-nav button:hover {background:#3d475b;border-color:#4e5b72;}
    .grafito-nacar .gs-nav button.gs-selected {background:#334659;border:1px solid #49647a;border-left:3px solid #8acbdc;}
    .grafito-nacar .gs-nav button.gs-selected label {color:#f6f9ff;font-weight:700;}
    .grafito-nacar .gs-heading {font-size:32px;color:#f0f3fb;font-weight:700;}
    .grafito-nacar .gs-kicker {color:#a6d4e7;font-size:11px;}
    .grafito-nacar .gs-muted {color:#b5bfd1;font-size:13px;}
    .grafito-nacar .gs-card {background:#252e3a;border:1px solid #3a485a;border-radius:9px;padding:14px 17px;}
    .grafito-nacar .gs-hero {background-image:linear-gradient(125deg,#344958,#30384d 55%,#3c344f);border:1px solid #607388;border-radius:20px;padding:18px;}
    .grafito-nacar .gs-hero-value {font-size:31px;color:#edf4ff;font-weight:700;}
    .grafito-nacar .gs-value,.grafito-nacar .gs-mini-value {color:#bde1f0;}
    .grafito-nacar .gs-section {font-size:16px;font-weight:700;color:#eef2fc;}
    .grafito-nacar .gs-row {background:#354052;border:1px solid #4b586b;border-radius:12px;padding:10px;}
    .grafito-nacar .gs-chip {color:#b5d8eb;background:#344558;border:1px solid #53657b;border-radius:10px;padding:7px;}
    .grafito-nacar button {background-image:linear-gradient(to bottom,#414d61,#333f51);border:1px solid #56667a;border-radius:10px;padding:7px 12px;color:#eff3fa;}
    .grafito-nacar button:hover {background:#4c5d73;border-color:#819ab4;}
    .grafito-nacar button.gs-selected,.grafito-nacar button.gs-primary {background-image:linear-gradient(to bottom,#879ac1,#657da5);border-color:#a2b8d2;color:#121f31;}
    .grafito-nacar button.gs-selected label,.grafito-nacar button.gs-primary label {color:#101e2d;font-weight:700;}
    .grafito-nacar .gs-warning {color:#eac58d;}
    .grafito-nacar .gs-home-tile {background:#262f3c;border:1px solid #374656;border-radius:8px;padding:7px 13px;}
    .grafito-nacar .gs-home-tile:hover {background:#344456;border-color:#65849b;}
    .grafito-nacar .gs-home-tile .gs-kicker {font-size:19px;color:#bfd5eb;}
    .grafito-nacar .gs-home-tile .gs-muted {color:#b6c3d4;font-size:12px;}
    .grafito-settings .gs-home-tile {padding:7px 12px;}
    .grafito-nacar entry {background:#252d3b;border-color:#526076;border-radius:12px;padding:8px;}
    .grafito-nacar scale trough {background:#435063;border-radius:6px;min-height:5px;border:0;}
    .grafito-nacar scale highlight {background-image:linear-gradient(to right,#7faace,#a69bcd);border:0;border-radius:6px;}
    .grafito-nacar scale slider {background:#e8effb;border:1px solid #acb8cf;box-shadow:none;}
    .grafito-nacar .gs-titlebar button.grafito-control-close {background:#ed8388;color:#401d25;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
    .grafito-nacar .gs-titlebar button.grafito-control-min {background:#e8bd73;color:#4a381c;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
    .grafito-nacar .gs-titlebar button.grafito-control-max {background:#91d2ad;color:#254734;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
    .grafito-nacar .gs-titlebar button.grafito-control-close:hover {background:#ff9c9f;}
    .grafito-nacar .gs-titlebar button.grafito-control-min:hover {background:#ffdb92;}
    .grafito-nacar .gs-titlebar button.grafito-control-max:hover {background:#b1edc5;}
    .grafito-nacar .gs-titlebar button.grafito-control-close:focus,
    .grafito-nacar .gs-titlebar button.grafito-control-min:focus,
    .grafito-nacar .gs-titlebar button.grafito-control-max:focus {border:1px solid #edf5ff;}
    .grafito-settings .gs-home-label {font-weight:600;font-size:15px;}
    .grafito-settings .gs-home-description {color:#b1bdd0;font-size:13px;}
    .grafito-settings .gs-home-arrow {color:#acbad0;font-size:21px;}
    .grafito-settings button:focus {outline:2px solid #9bcafa;outline-offset:-3px;}
    window.grafito-settings.grafito-nacar {background:#171921;}
    .grafito-nacar .gs-titlebar {border:0;padding:2px 8px 0;}
    .grafito-nacar .gs-nav {background-image:linear-gradient(to bottom,#30344a,#242735 74%);border:1px solid #3b4051;border-radius:17px;padding:12px 10px;}
    .grafito-nacar .gs-nav button {padding:4px 8px;border-radius:9px;border:0;}
    .grafito-nacar .gs-nav button.gs-selected {background:#2466d4;border:0;}
    .grafito-nacar .gs-nav button.gs-selected label {color:white;}
    .grafito-nacar .gs-nav-heading {font-size:20px;letter-spacing:0;}
    .grafito-nacar .gs-heading {font-size:26px;}
    .grafito-nacar .gs-section {font-size:16px;}
    .grafito-nacar .gs-desktop-top {border:0;padding:0;}
    .grafito-nacar entry {background:#252834;border:1px solid #424653;border-radius:10px;}
    .grafito-nacar .gs-card,.grafito-nacar .gs-row {background:#262933;border:1px solid #393c49;border-radius:15px;}
    .grafito-nacar .gs-hero,.grafito-nacar .gs-system-device {background-image:linear-gradient(115deg,#233d62,#323057 62%,#603c60);border:1px solid #525876;border-radius:17px;padding:14px 21px;}
    .grafito-nacar .gs-hero-value {color:white;font-size:26px;}
    .grafito-nacar .gs-system-device .gs-muted {color:#d6e3fa;}
    .grafito-nacar .gs-system-device .gs-kicker {color:#9de6ff;}
    .grafito-nacar .gs-group {background:#252832;border:1px solid #393e4c;border-radius:14px;padding:3px 8px;}
    .grafito-nacar button.gs-home-tile {border:0;border-bottom:1px solid #373a48;background:transparent;border-radius:0;padding:9px 7px;}
    .grafito-nacar button.gs-home-tile:last-child {border-bottom:0;}
    .grafito-nacar button.gs-home-tile:hover {background:#343949;border-radius:9px;}
    .grafito-nacar button.gs-primary,.grafito-nacar button.gs-selected {background:#2466d4;border-color:#508beb;}
    .grafito-nacar button.gs-primary label,.grafito-nacar button.gs-selected label {color:white;}
    .grafito-nacar button.gs-sample {padding:9px;border-radius:11px;}
    .grafito-nacar .gs-titlebar button label {color:#28232c;font-size:13px;}
    """)
    Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),theme,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION+1)
    def styled(widget,*classes):
        for klass in classes:widget.get_style_context().add_class(klass)
        return widget
    def text(value,klass=None):
        w=Gtk.Label(label=value);w.set_xalign(0);w.set_line_wrap(True)
        w.set_max_width_chars(60)
        if klass:styled(w,klass)
        return w
    def add(box,w):
        box.pack_start(w,False,False,0);return w
    def col(spacing=10):
        return Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=spacing)
    def button(title,cb=None,klass=None):
        b=Gtk.Button(label=title)
        if cb:b.connect("clicked",cb)
        if klass:styled(b,klass)
        return b
    def mark(b,on):
        c=b.get_style_context()
        if on:c.add_class("gs-selected")
        else:c.remove_class("gs-selected")
    def card(page,title,subtitle=None):
        b=styled(col(10),"gs-card");add(page,b);add(b,text(title,"gs-section"))
        if subtitle:add(b,text(subtitle,"gs-muted"))
        return b
    # Native Pixbuf vector decoding. No new Python Cairo dependency or daemon.
    def set_vector(widget,svg,fallback="preferences-system-symbolic"):
        try:
            loader=GdkPixbuf.PixbufLoader.new_with_type("svg");loader.write(svg.encode("utf-8"));loader.close();widget.set_from_pixbuf(loader.get_pixbuf())
        except (GLib.Error,ValueError):widget.set_from_icon_name(fallback,Gtk.IconSize.DIALOG)
    def icon(kind):
        colors={"brand":("#46dcc8","#167b98"),"home":("#96a9c6","#536483"),"display":("#37caff","#0369df"),"look":("#e490ff","#7130d9"),
                "audio":("#ff866a","#e13654"),"graphics":("#64dca3","#039873"),"sounds":("#ff7bc5","#bb3789"),
                "notifications":("#ffc95a","#f37913"),"pointer":("#67afff","#3451ea"),"help":("#a190ff","#5341ce")}
        paths={"brand":"M6 17.5L17.5 6 29 17.5 17.5 29Z M11 17.5L17.5 11 24 17.5","home":"M7 17L17.5 8 28 17V27H20V20H15V27H7Z","display":"M8 22V10Q8 9 10 9H25Q27 9 27 11V21Q27 22 25 22ZM17.5 22V26M13 26H22","look":"M17.5 7L28 17.5 17.5 28 7 17.5ZM11 17.5L17.5 24 24 17.5","audio":"M8 14H12L18 9V26L12 21H8ZM22 12Q28 17.5 22 23","notifications":"M10 23H25L23 20V15Q23 9 17.5 9T12 15V20ZM15 25Q17.5 29 20 25","pointer":"M10 8L26 19 19 20 22 27 18 29 15 22 10 25Z","help":"M7 10H28V25H7ZM11 14H24M11 18H24M13 22H22","graphics":"M7 10H28V24H7ZM10 14H21V20H10ZM24 14V20M12 24V27M17 24V27M22 24V27","sounds":"M7 18H10L13 10 17 26 21 12 24 18H28"}
        hi,lo=colors[kind]
        svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 35 35"><defs><linearGradient id="g" x2=".28" y2="1"><stop stop-color="{hi}"/><stop offset="1" stop-color="{lo}"/></linearGradient></defs><rect x="1" y="1" width="33" height="33" rx="9" fill="url(#g)" stroke="white" stroke-opacity=".28"/><path d="{paths[kind]}" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>'
        widget=Gtk.Image();widget.set_size_request(32,32);set_vector(widget,svg);return widget
    def nav_item(title,key,callback):
        b=Gtk.Button();row=Gtk.Box(spacing=10);row.pack_start(icon(key),False,False,0);row.pack_start(text(title),True,True,0);b.add(row);b.connect("clicked",callback);return b
    def grid_buttons(box,items,callback,columns=3,samples=False):
        g=Gtk.Grid(column_spacing=8,row_spacing=8,column_homogeneous=True)
        found={}
        for i,(label,key) in enumerate(items):
            if samples:
                b=styled(Gtk.Button(),"gs-sample")
                row=Gtk.Box(spacing=10);pic=Gtk.Image();set_vector(pic,setting_sample(key))
                row.pack_start(pic,False,False,0);row.pack_start(text(label),True,True,0);b.add(row)
                b.get_accessible().set_name(label)
                b.connect("clicked",lambda _,k=key:callback(k))
            else:b=button(label,lambda _,k=key:callback(k))
            g.attach(b,i%columns,i//columns,1,1);found[key]=b
        add(box,g);return found
    # Independent page scroll: keep navigation reachable while reading long settings.
    shell=Gtk.Box(spacing=22);shell.set_halign(Gtk.Align.FILL);shell.set_border_width(12)
    outer.pack_start(shell,True,True,0)
    nav_scroll=Gtk.ScrolledWindow();nav_scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
    nav_scroll.set_size_request(232,-1);shell.pack_start(nav_scroll,False,False,0)
    nav=styled(col(3),"gs-nav");nav.set_valign(Gtk.Align.FILL);nav_scroll.add(nav)
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.AUTOMATIC,Gtk.PolicyType.AUTOMATIC)
    content=col(10);shell.pack_start(content,True,True,0)
    topbar=styled(Gtk.Box(spacing=12),"gs-desktop-top")
    headings=col(3);headings.set_valign(Gtk.Align.CENTER)
    page_title=add(headings,text("Sistema","gs-heading"))
    page_hint=add(headings,text("","gs-muted"))
    topbar.pack_start(headings,True,True,0)
    titles={}
    nav_search=Gtk.SearchEntry();nav_search.set_placeholder_text("Buscar una configuración");nav_search.set_size_request(285,-1)
    topbar.pack_end(nav_search,False,False,0);add(content,topbar)
    content.pack_start(scroll,True,True,0)
    brand=Gtk.Box(spacing=10);brand.pack_start(icon("brand"),False,False,0)
    brand_words=col(1);add(brand_words,text("Grafito","gs-nav-heading"));brand_style=add(brand_words,text("ULTRA","gs-micro"));brand.pack_start(brand_words,True,True,0);add(nav,brand)
    add(nav,text("SISTEMA","gs-sidebar-group"))
    stack=Gtk.Stack();stack.set_transition_type(Gtk.StackTransitionType.NONE);stack.set_hhomogeneous(False);stack.set_vhomogeneous(False)
    stack.set_size_request(520,-1);stack.set_hexpand(True);stack.set_valign(Gtk.Align.START);scroll.add(stack)
    tabs={}
    def select(name):
        title,hint=titles[name]
        page_title.set_text(title)
        page_hint.set_text(hint)
        page_hint.set_visible(name!="home")
        stack.set_visible_child_name(name)
        scroll.get_vadjustment().set_value(0)
        for k,b in tabs.items():mark(b,k==name)
    pages={}
    for name,title,sub in [
        ("home","Sistema","Configuración de tu equipo y escritorio"),
        ("display","Pantalla","Resolución y frecuencia de salida"),
        ("graphics","Gráficos y juegos","Pantalla, aceleración y herramientas de diagnóstico"),
        ("look","Apariencia","Personaliza el material y el acento"),
        ("audio","Audio","Mezclador profesional y salida real PipeWire"),
        ("sounds","Sonidos UI","Identidad sonora y avisos del escritorio"),
        ("notifications","Notificaciones","Prueba y consulta los avisos de las aplicaciones"),
        ("pointer","Ratón","Sensibilidad del puntero y precisión física"),
        ("help","Atajos","Acciones de escritorio y ventanas")]:
        titles[name]=(title,sub)
        page=col(13)
        stack.add_named(page,name);pages[name]=page
        if name=="look":add(nav,text("ESCRITORIO","gs-sidebar-group"))
        if name=="audio":add(nav,text("MULTIMEDIA","gs-sidebar-group"))
        if name=="pointer":add(nav,text("ENTRADA","gs-sidebar-group"))
        tabs[name]=add(nav,nav_item(title,name,lambda _,k=name:select(k)))

    nav_names={"home":"inicio control ultra equipo","display":"pantalla resolución frecuencia monitores","graphics":"gráficos drivers gpu vulkan xwayland juegos steam proton diagnóstico rendimiento","look":"apariencia personalización fondo estilo tema color acento","audio":"audio sonido volumen mezclador ecualizador salida dispositivos","sounds":"sonidos ui avisos preescucha","notifications":"notificaciones no molestar concentración historial","pointer":"ratón sensibilidad puntero mouse precisión","help":"atajos teclado ventanas escritorios espacios"}
    import unicodedata
    def normalized(value):
        return "".join(c for c in unicodedata.normalize("NFKD",value.casefold()) if not unicodedata.combining(c))
    home_tiles={};home_groups=[]
    def matching():
        q=normalized(nav_search.get_text().strip())
        return [k for k,v in nav_names.items() if k!="home" and all(term in normalized(v) for term in q.split())]
    def filter_nav(_):
        q=nav_search.get_text().strip()
        hits=matching()
        if q:select("home")
        for k,b in home_tiles.items():b.set_visible(not q or k in hits)
        for group,keys in home_groups:group.set_visible(not q or any(k in hits for k in keys))
        search_status.set_visible(bool(q))
        search_status.set_text(f"{len(hits)} coincidencia(s)" if hits else "Sin resultados. Prueba pantalla, volumen o Vulkan.")
    def activate_search(_):
        hits=matching()
        if nav_search.get_text().strip() and len(hits)==1:select(hits[0])
    nav_search.connect("search-changed",filter_nav)
    nav_search.connect("activate",activate_search)

    adaptive_rows=[]
    def responsive(_,allocation):
        # Keep navigation separate from the page, stack only the content rows.
        narrow=allocation.width<620
        orientation=Gtk.Orientation.VERTICAL if narrow else Gtk.Orientation.HORIZONTAL
        width=375 if narrow else 520
        if stack.get_size_request()[0]!=width:stack.set_size_request(width,-1)
        for row in adaptive_rows:
            if row.get_orientation()!=orientation:row.set_orientation(orientation)
    scroll.connect("size-allocate",responsive)
    config=Path.home()/".config"
    home=pages["home"]
    overview=styled(Gtk.Box(spacing=18),"gs-system-device");adaptive_rows.append(overview);add(home,overview)
    device=col(7);overview.pack_start(device,True,True,0)
    add(device,text("ESTE EQUIPO","gs-kicker"))
    add(device,text("ULTRA LinuX","gs-hero-value"))
    signal=os.environ.get("GRAFITO_ACTUAL_MODE","")
    label_mode=re.sub(r"^(\d+)x(\d+)@(\d+(?:\.\d+)?)$",r"\1 × \2   ·   \3 Hz",signal)
    add(device,text(label_mode or "Pantalla sin identificar","gs-muted"))
    kernel_text=add(device,text("Linux "+os.uname().release,"gs-muted"));kernel_text.set_selectable(True)
    device_art=Gtk.Image();overview.pack_end(device_art,False,False,0)
    set_vector(device_art,display_svg(),"video-display-symbolic")
    search_status=text("","gs-muted");search_status.set_no_show_all(True);add(home,search_status)
    for group_name,entries in [
        ("Hardware y rendimiento",[
            ("display","Pantalla","Monitores, resolución y frecuencia"),
            ("graphics","Gráficos y juegos","Vulkan, XWayland y rendimiento"),
            ("audio","Audio","Volumen, dispositivos, mezcla y ecualizador")]),
        ("Experiencia de escritorio",[
            ("look","Personalización","Tema, fondo, acabado y color de acento"),
            ("notifications","Notificaciones","Avisos, historial y concentración"),
            ("sounds","Sonidos UI","Identidad sonora, niveles y preescucha")]),
        ("Interacción",[
            ("pointer","Ratón","Sensibilidad, precisión y perfiles"),
            ("help","Atajos","Teclado, ventanas y espacios de trabajo")])
    ]:
        group=col(5);add(home,group);add(group,text(group_name,"gs-section"))
        rows=styled(col(0),"gs-group");add(group,rows)
        keys=[]
        for key,title,description in entries:
            keys.append(key)
            tile=styled(Gtk.Button(),"gs-home-tile")
            row=Gtk.Box(spacing=13);row.pack_start(icon(key),False,False,0)
            labels=col(2);add(labels,text(title,"gs-home-label"));add(labels,text(description,"gs-home-description"))
            row.pack_start(labels,True,True,0);row.pack_end(text("›","gs-home-arrow"),False,False,0)
            tile.add(row);tile.connect("clicked",lambda _,k=key:select(k));add(rows,tile);home_tiles[key]=tile
        home_groups.append((group,keys))

    notice=card(pages["notifications"],"Centro de avisos","Gestiona las notificaciones de la sesión Grafito. Los avisos críticos siguen visibles en modo No molestar.")
    notice_result=add(notice,text("Consulta el estado de Mako.","gs-muted"))
    notice_busy=[False]
    def notice_command(args,verb):
        if notice_busy[0]:return
        notice_busy[0]=True;notice_result.set_text("Consultando…")
        def worker():
            try:
                r=subprocess.run(args,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=2)
                if r.returncode!=0:message="Servicio no disponible o acción rechazada."
                elif verb=="estado":message="Modos activos: "+(" · ".join(r.stdout.strip().splitlines())[:160] or "sin datos")
                else:message=verb+" · comando confirmado por el servicio."
            except (OSError,subprocess.TimeoutExpired):message="Servicio de avisos no disponible."
            def apply():
                notice_busy[0]=False;notice_result.set_text(message);return False
            GLib.idle_add(apply)
        threading.Thread(target=worker,daemon=True,name="grafito-avisos").start()
    notice_grid=Gtk.Grid(column_spacing=8,row_spacing=8,column_homogeneous=True);add(notice,notice_grid)
    for i,(label,args,verb) in enumerate([
        ("Consultar estado",["/usr/bin/makoctl","mode"],"estado"),
        ("No molestar",["/usr/bin/makoctl","mode","-a","do-not-disturb"],"No molestar solicitado"),
        ("Volver a avisos",["/usr/bin/makoctl","mode","-r","do-not-disturb"],"Avisos solicitados"),
        ("Descartar avisos",["/usr/bin/makoctl","dismiss","-a"],"Descartar"),
        ("Restaurar último",["/usr/bin/makoctl","restore"],"Restaurar"),
        ("Enviar prueba",["/usr/bin/notify-send","-a","Grafito","Grafito","Prueba de la sesión"],"Notificación de prueba enviada"),
    ]):
        notice_grid.attach(button(label,lambda _,a=args,v=verb:notice_command(a,v)),i%2,i//2,1,1)
    add(notice,text("No modifica permisos de aplicaciones. El sonido se controla en Sonidos UI.","gs-muted"))
    def atomic(path,value,prefix):
        path.parent.mkdir(mode=0o700,exist_ok=True)
        name=None
        try:
            with tempfile.NamedTemporaryFile(mode="w",dir=path.parent,prefix=prefix,delete=False) as f:
                name=f.name;f.write(value);f.flush();os.fsync(f.fileno())
            os.replace(name,path);name=None
        finally:
            if name:
                try:os.unlink(name)
                except OSError:pass
    def read_small(path,limit=128):
        try:
            if path.is_file() and not path.is_symlink() and path.stat().st_size<=limit:return path.read_text()
        except (OSError,UnicodeError):pass
        return ""
    style_path=config/"grafito-settings-style"
    style_state=[grafito_initial_style()]
    if os.environ.get("GRAFITO_TEST_INPUT")=="1" and os.environ.get("GRAFITO_TEST_SETTINGS_STYLE") in ("onix","eclipse","fluent","nacar"):
        style_state[0]=os.environ["GRAFITO_TEST_SETTINGS_STYLE"]
    style_buttons={};style_refreshers=[];style_result=[None]
    def apply_style(key,persist=True):
        if key not in ("onix","eclipse","fluent","nacar"):return
        if persist:
            try:atomic(style_path,key+"\n",".grafito-style-")
            except OSError as exc:
                if style_result[0]:style_result[0].set_text("No se pudo guardar: "+str(exc))
                return
        style_state[0]=key;context=win.get_style_context()
        for cls in ("grafito-eclipse","grafito-fluent","grafito-nacar","grafito-nacar-native","grafito-fluent-native"):context.remove_class(cls)
        if key=="eclipse":context.add_class("grafito-eclipse")
        if key=="fluent":context.add_class("grafito-fluent")
        if key=="nacar":context.add_class("grafito-nacar");context.add_class("grafito-nacar-native")
        name={"onix":"Ónix","eclipse":"Eclipse","fluent":"Fluent","nacar":"Nácar"}[key]
        brand_style.set_text("0.57   ·   "+name);head=outer.get_children()[0]
        getattr(head,"grafito_restyle",lambda _:None)(key)
        getattr(head,"grafito_name",head.get_children()[0]).set_text("Configuración")
        for k,bt in style_buttons.items():mark(bt,k==key)
        for refresh in style_refreshers:refresh(key)
        if style_result[0]:style_result[0].set_text("Estilo guardado: "+name if persist else "Estilo activo: "+name)
    apply_style(style_state[0],False)
    actual=os.environ.get("GRAFITO_ACTUAL_MODE","No disponible")
    modes=[x for x in dict.fromkeys(os.environ.get("GRAFITO_AVAILABLE_MODES","").split(",")) if re.fullmatch(r"\d+x\d+@\d+(?:\.\d+)?",x)]
    saved=read_small(config/"grafito-display-mode").strip()
    selected=[saved if saved in modes else actual if actual in modes else modes[0] if modes else ""]
    display=pages["display"]
    physical=styled(col(10),"gs-hero");add(display,physical);add(physical,text("SEÑAL FÍSICA  /  DRM-KMS","gs-kicker"))
    hero_row=Gtk.Box(spacing=20);adaptive_rows.append(hero_row);add(physical,hero_row)
    monitor=Gtk.Image();monitor.set_size_request(250,145);hero_row.pack_start(monitor,False,False,0)
    mode_match=re.fullmatch(r"(\d+)x(\d+)@(\d+(?:\.\d+)?)",actual)
    ratio=float(mode_match[1])/max(1,float(mode_match[2])) if mode_match else 16/9
    set_vector(monitor,display_svg(ratio),"video-display-symbolic")
    facts=col(7);hero_row.pack_start(facts,True,True,0)
    add(facts,text((mode_match[1]+" × "+mode_match[2]) if mode_match else actual,"gs-hero-value"))
    add(facts,text((mode_match[3]+" Hz") if mode_match else "Frecuencia sin verificar","gs-value"))
    add(facts,text("Modo actual de salida. Vista proporcional ilustrada.","gs-muted"));add(facts,text("VULKAN  /  RENDER NATIVO","gs-subtle"))
    choices=card(display,"Modo de video","Elige resolución y frecuencia. Se guardan automáticamente para la próxima sesión.")
    add(choices,text("RESOLUCIÓN","gs-kicker"))
    rates=col(8);rate_buttons={};res_buttons={};mode_ready=[False]
    def rate_selected(mode):
        selected[0]=mode
        for k,b in rate_buttons.items():mark(b,k==mode)
        if mode_ready[0]:save_mode(None)
    def resolution_selected(res):
        for k,b in res_buttons.items():mark(b,k==res)
        for child in rates.get_children():rates.remove(child)
        available=[m for m in modes if m.split("@",1)[0]==res]
        if selected[0] not in available:
            same=[m for m in available if selected[0].split("@")[-1]==m.split("@")[-1]]
            selected[0]=(same or available or [""])[0]
        rate_buttons.clear()
        rate_buttons.update(grid_buttons(rates,[(m.split("@")[1]+" Hz",m) for m in available],rate_selected))
        rate_selected(selected[0]);rates.show_all()
    resolutions=list(dict.fromkeys(m.split("@")[0] for m in modes))
    res_buttons.update(grid_buttons(choices,[(r.replace("x"," × "),r) for r in resolutions],resolution_selected,2))
    add(choices,text("FRECUENCIA","gs-kicker"));add(choices,rates)
    status=add(choices,text("Modo guardado: "+saved+" Hz" if saved in modes else "No hay otro modo guardado.","gs-muted"))
    def save_mode(_):
        if selected[0] not in modes:return
        try:
            atomic(config/"grafito-display-mode",selected[0]+"\n",".grafito-mode-")
            status.set_text("Guardado: "+selected[0]+" Hz. Sal con Super+Shift+M y vuelve a Grafito.")
        except OSError as exc:status.set_text("No se pudo guardar: "+str(exc))
    def restore_active(_):
        if actual in modes:
            selected[0]=actual;resolution_selected(actual.split("@")[0])
    save_button=add(choices,button("Volver al modo activo",restore_active));save_button.set_halign(Gtk.Align.START)
    if modes:
        resolution_selected(selected[0].split("@")[0]);mode_ready[0]=True
        save_button.set_sensitive(actual in modes)
    else:save_button.set_sensitive(False);status.set_text("No se encontraron modos para este conector.")
    graphics=pages["graphics"]
    play=styled(col(12),"gs-hero");add(graphics,play)
    add(play,text("JUEGOS","gs-kicker"))
    add(play,text("Preparar una partida","gs-hero-value"))
    tools=Gtk.Grid(column_spacing=8,row_spacing=8,column_homogeneous=True);add(play,tools)
    play_status=add(play,text("Super + F11 inicia el registro. Super + Shift + F11 marca un tirón durante la partida.","gs-muted"))
    def game_tool(_,code):
        if code not in (0x65,0x5b,0x62,0x63):return
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as sk:
                sk.settimeout(.15)
                sk.sendto(bytes([code]),str(Path(os.environ["XDG_RUNTIME_DIR"])/"grafito-actions"))
            play_status.set_text("Solicitud enviada. Comprueba el resultado en la herramienta de juegos.")
        except (OSError,KeyError):
            play_status.set_text("El servicio de juegos de Grafito no está disponible.")
    for i,(label,code) in enumerate([("Abrir biblioteca",0x65),("Monitor en vivo",0x5b),("Iniciar diagnóstico",0x62),("Marcar incidencia",0x63)]):
        bt=button(label,klass="gs-primary" if i==0 else None)
        bt.connect("clicked",game_tool,code);tools.attach(bt,i%2,i//2,1,1)
    gpu_card=card(graphics,"Motor gráfico","Vulkan compone el escritorio. XWayland ejecuta aplicaciones X11.")
    add(gpu_card,text("Vulkan   ·   DRM / KMS","gs-chip"))
    version="No disponible en esta sesión"
    try:
        with Path("/proc/driver/nvidia/version").open(encoding="utf8",errors="replace") as f:
            reported=f.readline(512).strip()
        if reported:version=reported
    except OSError:pass
    add(gpu_card,text("Módulo NVIDIA informado por el kernel","gs-kicker"))
    driver_label=add(gpu_card,text(version,"gs-muted"));driver_label.set_selectable(True)
    add(gpu_card,text(label_mode or "Pantalla sin identificar","gs-muted"))
    x11=card(graphics,"Juegos XWayland","Automático intenta DRI3/Present con DMA-BUF y vuelve a software si el arranque no es compatible.")
    xcfg=config/"grafito-xwayland-mode"
    xmode=read_small(xcfg,32).strip()
    if xmode not in ("auto","software"):xmode="auto"
    xstatus=add(x11,text("Preferencia guardada: "+("Automático" if xmode=="auto" else "Software de rescate"),"gs-muted"))
    xbuttons={}
    def xwayland_mode(key):
        if key not in ("auto","software"):return
        try:
            atomic(xcfg,key+"\n",".grafito-xwayland-")
            if read_small(xcfg,32).strip()!=key:raise OSError("lectura de verificación distinta")
            for k,b in xbuttons.items():mark(b,k==key)
            xstatus.set_text("Guardado y verificado: "+("Automático" if key=="auto" else "Software de rescate")+". Sal con Super+Shift+M y vuelve a Grafito para aplicar.")
        except OSError as exc:xstatus.set_text("No se pudo guardar: "+str(exc))
    xbuttons.update(grid_buttons(x11,[("Automático (GPU)","auto"),("Software (rescate)","software")],xwayland_mode,2))
    for k,b in xbuttons.items():mark(b,k==xmode)
    if os.environ.get("GRAFITO_XWAYLAND_BUILT")=="0":
        for bt in xbuttons.values():bt.set_sensitive(False)
        add(x11,text("Esta compilación no incluye XWayland.","gs-warning"))
    add(x11,text("Comprueba la aceleración en el informe gráfico después de reiniciar la sesión.","gs-muted"))
    diag=card(graphics,"Diagnóstico y presentación","Consulta capacidades e informe en la terminal de ULTRA. No confundas el modo configurado con el resultado de la sesión.")
    diag_status=add(diag,text("No se ha solicitado un informe.","gs-muted"))
    def open_graphics_report(_):
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as sk:
                sk.sendto(bytes([0x5c]),str(Path(os.environ["XDG_RUNTIME_DIR"])/"grafito-actions"))
            diag_status.set_text("Solicitud enviada al compositor. Consulta el informe en la terminal.")
        except (OSError,KeyError):diag_status.set_text("El servicio de diagnóstico no está disponible en esta sesión.")
    add(diag,button("Abrir diagnóstico gráfico",open_graphics_report,"gs-primary"))
    present=card(graphics,"Presentación KMS","Prueba experimental de eventos de pantalla. La opción clásica conserva la ruta bloqueante.")
    pcfg=config/"grafito-present-mode"
    pmode=read_small(pcfg,32).strip()
    if pmode not in ("blocking","event"):pmode="blocking"
    pstatus=add(present,text("Preferencia guardada: "+("Eventos (experimental)" if pmode=="event" else "Bloqueante (rescate)"),"gs-muted"))
    pbuttons={}
    def select_present(key):
        if key not in ("blocking","event"):return
        try:
            atomic(pcfg,key+"\n",".grafito-present-")
            if read_small(pcfg,32).strip()!=key:raise OSError("lectura de verificación distinta")
            for k,b in pbuttons.items():mark(b,k==key)
            pstatus.set_text("Preferencia guardada y verificada. Reinicia la sesión; consulta diagnóstico para confirmar la ruta.")
        except OSError as exc:pstatus.set_text("No se pudo guardar: "+str(exc))
    pbuttons.update(grid_buttons(present,[("Bloqueante (rescate)","blocking"),("Eventos (experimental)","event")],select_present,2))
    for k,b in pbuttons.items():mark(b,k==pmode)
    add(present,text("Si el controlador falla con eventos, vuelve al modo bloqueante desde la sesión de rescate.","gs-warning"))
    cfg=config/"grafito-appearance";appearance={"glass":"1","accent":"0"}
    for line in read_small(cfg).splitlines():
        k,_,v=line.partition("=")
        if k=="glass" and v in ("0","1"):appearance[k]=v
        if k=="accent" and v in tuple(map(str,range(5))):appearance[k]=v
    style_card=card(pages["look"],"Identidad visual","Elige un tema para ver el cambio aquí. Vuelve a abrir las demás aplicaciones para actualizar su aspecto.")
    style_buttons.update(grid_buttons(style_card,[("Nácar","nacar"),("Fluent","fluent"),("Ónix","onix"),("Eclipse","eclipse")],apply_style,2,samples=True));style_result[0]=add(style_card,text("Estilo activo: "+style_state[0],"gs-muted"));apply_style(style_state[0],False)
    material=card(pages["look"],"Superficies","Cristal para profundidad y reflejos; mate para un escritorio sobrio.")
    accent=card(pages["look"],"Color de acento","El color identifica elementos activos y controles.")
    result=add(pages["look"],text("Cambios guardados automáticamente.","gs-muted"))
    look_buttons={}
    def save_appearance(key,val):
        candidate=dict(appearance);candidate[key]=val
        try:
            atomic(cfg,"glass="+candidate["glass"]+"\naccent="+candidate["accent"]+"\n",".grafito-look-")
            appearance.update(candidate)
            for k,b in look_buttons[key].items():mark(b,k==val)
            result.set_text("Apariencia guardada.")
        except OSError as exc:result.set_text("No se pudo guardar: "+str(exc))
    look_buttons["glass"]=grid_buttons(material,[("Cristal","1"),("Mate","0")],lambda v:save_appearance("glass",v),2)
    look_buttons["accent"]=grid_buttons(accent,[(name,str(i)) for i,name in enumerate(["Cian","Azul","Violeta","Ámbar","Coral"])],lambda v:save_appearance("accent",v),samples=True)
    for key,bs in look_buttons.items():
        for k,b in bs.items():mark(b,k==appearance[key])
    wallpapers=card(pages["look"],"Fondo de escritorio","Imagen fija en Vulkan. Sin otro proceso residente; los cambios se aplican al iniciar la próxima sesión.")
    wall_cfg=config/"grafito-wallpaper"
    wall_custom=config/"grafito-wallpaper-custom.rgba"
    wall_choice=read_small(wall_cfg,32).strip()
    if wall_choice not in ("lumen","marea","prisma","custom"):wall_choice="lumen"
    wall_status=add(wallpapers,text("Fondo elegido: "+wall_choice,"gs-muted"))
    wall_buttons={}
    def pick_wall(key):
        if key=="custom" and (not wall_custom.is_file() or wall_custom.is_symlink() or wall_custom.stat().st_size!=1920*1080*4):
            wall_status.set_text("Importa primero una imagen PNG o JPEG.");return
        try:
            atomic(wall_cfg,key+"\n",".grafito-wall-")
            for k,b in wall_buttons.items():mark(b,k==key)
            wall_status.set_text("Fondo guardado: "+key+". Se aplica al volver a Grafito.")
        except OSError as exc:wall_status.set_text("No se pudo guardar: "+str(exc))
    wall_buttons.update(grid_buttons(wallpapers,[("Lumen","lumen"),("Marea","marea"),("Prisma","prisma"),("Personal","custom")],pick_wall,2))
    for k,b in wall_buttons.items():mark(b,k==wall_choice)
    def import_wall(_):
        dialog=Gtk.FileChooserDialog(title="Importar fondo",parent=win,action=Gtk.FileChooserAction.OPEN)
        dialog.add_buttons("Cancelar",Gtk.ResponseType.CANCEL,"Importar",Gtk.ResponseType.OK)
        f=Gtk.FileFilter();f.set_name("Imágenes PNG / JPEG");f.add_mime_type("image/png");f.add_mime_type("image/jpeg");dialog.add_filter(f)
        filename=dialog.get_filename() if dialog.run()==Gtk.ResponseType.OK else None
        dialog.destroy()
        if not filename:return
        temp=None
        try:
            source=Path(filename)
            if not source.is_file() or source.stat().st_size>64*1024*1024:raise ValueError("archivo demasiado grande o no regular")
            fmt,w,h=GdkPixbuf.Pixbuf.get_file_info(str(source))
            if not fmt or fmt.get_name() not in ("png","jpeg") or not(0<w<=8192 and 0<h<=8192 and w*h<=36_000_000):
                raise ValueError("se requiere PNG/JPEG de hasta 8192 píxeles por lado")
            src=GdkPixbuf.Pixbuf.new_from_file_at_scale(str(source),1920,1080,True)
            dst=GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB,True,8,1920,1080);dst.fill(0x000000ff)
            sw,sh=src.get_width(),src.get_height();x,y=(1920-sw)//2,(1080-sh)//2
            src.composite(dst,x,y,sw,sh,x,y,1.,1.,GdkPixbuf.InterpType.BILINEAR,255)
            pixels=dst.get_pixels();stride=dst.get_rowstride()
            raw=b"".join(pixels[i*stride:i*stride+1920*4] for i in range(1080))
            if len(raw)!=1920*1080*4:raise ValueError("tamaño inesperado")
            config.mkdir(mode=0o700,exist_ok=True)
            with tempfile.NamedTemporaryFile(mode="wb",dir=config,prefix=".grafito-wallimage-",delete=False) as file:
                temp=file.name;file.write(raw);file.flush();os.fsync(file.fileno())
            os.replace(temp,wall_custom);temp=None;pick_wall("custom")
        except (OSError,ValueError,GLib.Error) as exc:wall_status.set_text("No se pudo importar: "+str(exc))
        finally:
            if temp:
                try:os.unlink(temp)
                except OSError:pass
    add(wallpapers,button("Importar imagen personal…",import_wall,"gs-primary"))
    pointer=card(pages["pointer"],"Sensibilidad","Ajuste lineal del desplazamiento; conserva la precisión del movimiento.")
    try:gain=max(100,min(200,int(read_small(config/"grafito-pointer-sensitivity",16).strip())))
    except ValueError:gain=150
    gain_value=add(pointer,text(f"×{gain/100:.1f}","gs-value"))
    gain_scale=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,100,200,10)
    gain_scale.set_draw_value(False);gain_scale.set_value(gain);gain_scale.set_hexpand(True)
    add(pointer,gain_scale)
    status_gain=add(pointer,text("El cambio se aplica sin reiniciar en aproximadamente dos segundos.","gs-muted"))
    def change_gain(_):
        gain_value.set_text(f"×{gain_scale.get_value()/100:.1f}")
        try:
            atomic(config/"grafito-pointer-sensitivity",str(round(gain_scale.get_value()))+"\n",".grafito-pointer-")
            status_gain.set_text("Sensibilidad guardada · se aplica en la sesión actual.")
        except OSError as exc:status_gain.set_text("No se pudo guardar: "+str(exc))
    gain_scale.connect("value-changed",change_gain)
    presets=card(pages["pointer"],"Perfiles rápidos","Elige una sensibilidad real. El deslizador permite ajustar después.")
    grid_buttons(presets,[("Precisión ×1.0",100),("Equilibrio ×1.5",150),("Rápido ×2.0",200)],lambda v:gain_scale.set_value(v),3)
    output=card(pages["audio"],"Salida predeterminada","Nivel real del sistema")
    selector=InlineChoice();add(output,selector);selector.set_sensitive(False)
    audio_row=Gtk.Box(spacing=18);adaptive_rows.append(audio_row);add(output,audio_row)
    gauge=Gtk.Image();gauge.set_size_request(110,105);audio_row.pack_start(gauge,False,False,0)
    audio_facts=col(7);audio_row.pack_start(audio_facts,True,True,0)
    audio=add(audio_facts,text("Consultando…","gs-hero-value"));add(audio_facts,text("Ganancia real de salida · no es un medidor de señal","gs-muted"))
    scale=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,0,100,1);scale.set_draw_value(False);scale.set_hexpand(True);add(audio_facts,scale);scale.set_sensitive(False)
    state={"closed":False,"updating":False,"busy":False,"timer":0,"available":False,"actual":0.0}
    gauge_key=[None]
    def refresh_gauge():
        key=(state["available"],round(state["actual"],1))
        if key==gauge_key[0]:return
        gauge_key[0]=key
        over=state["actual"]>100;cap=500 if over else 100;fraction=max(0,min(1,state["actual"]/cap)) if state["available"] else 0
        color="#ffbd7b" if over else "#a392e9";value=219.9*fraction
        svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="110" height="105" viewBox="0 0 110 105"><defs><linearGradient id="g"><stop stop-color="#65dce6"/><stop offset="1" stop-color="{color}"/></linearGradient></defs><circle cx="55" cy="52" r="35" fill="none" stroke="#283347" stroke-width="9"/><circle cx="55" cy="52" r="35" fill="none" stroke="url(#g)" stroke-width="9" stroke-linecap="round" stroke-dasharray="{value:.1f} 219.9" transform="rotate(-90 55 52)" opacity="{1 if fraction>0 else 0}"/><text x="55" y="56" text-anchor="middle" font-family="sans-serif" font-size="12" fill="#b8cbd8">{"GAIN" if state["available"] else "N/D"}</text></svg>'
        set_vector(gauge,svg,"audio-volume-medium-symbolic")
    refresh_gauge()
    boost=Gtk.CheckButton(label="Amplificación profesional (hasta 500 %)");add(output,boost)
    boost.set_sensitive(False)
    add(output,text("MODO NORMAL · 0–100 %", "gs-chip"))
    add(output,text("Más de 100 % puede distorsionar o producir un volumen peligroso. Actívalo solo si lo necesitas.","gs-warning"))
    mute=add(output,button("Silenciar / restaurar"));mute.set_halign(Gtk.Align.START);mute.set_sensitive(False)
    info=add(output,text("Los ajustes se aplican a la salida de audio real.","gs-muted"))
    soundscard=card(pages["sounds"],"Sonidos del escritorio","Dos acabados de los 14 avisos originales de ULTRA. La preferencia se guarda solo para Grafito.")
    sound_style_path=config/"grafito-sonidos-estilo";sound_mode_path=config/"grafito-sonidos-modo"
    sound_style=InlineChoice();sound_mode=InlineChoice()
    for ident,name in (("onix","Ónix · suave"),("clasico","Clásico · BMO / Neon")):sound_style.append(ident,name)
    for ident,name in (("heredar","Heredar preferencias de ULTRA"),("basicos","Solo avisos importantes"),("si","Todos los eventos disponibles"),("no","Silencio")):sound_mode.append(ident,name)
    selected_style=read_small(sound_style_path,32).strip()
    selected_mode=read_small(sound_mode_path,32).strip()
    sound_style.set_active_id(selected_style if selected_style in ("onix","clasico") else "onix")
    sound_mode.set_active_id(selected_mode if selected_mode in ("heredar","basicos","si","no") else "heredar")
    def sound_row(title,description,control):
        row=styled(Gtk.Box(spacing=15),"gs-row");adaptive_rows.append(row);add(soundscard,row)
        left=col(3);add(left,text(title,"gs-section"));add(left,text(description,"gs-muted"))
        row.pack_start(left,True,True,0);control.set_size_request(245,-1);row.pack_end(control,False,False,0)
    sound_row("Acabado","Elige entre el sonido suave y el clásico.",sound_style)
    sound_row("Avisos automáticos","Decide qué eventos pueden reproducirse.",sound_mode)
    sound_status=add(soundscard,text("Prueba a un nivel reducido, sin alterar el volumen maestro.","gs-muted"))
    def save_sound(w,path,valid):
        value=w.get_active_id()
        if value not in valid:return
        try:atomic(path,value+"\n",".grafito-sound-");sound_status.set_text("Preferencia guardada")
        except OSError:sound_status.set_text("No se pudo guardar")
    sound_style.connect("changed",save_sound,sound_style_path,("onix","clasico"))
    sound_mode.connect("changed",save_sound,sound_mode_path,("heredar","basicos","si","no"))
    preview_box=Gtk.Box(spacing=8);adaptive_rows.append(preview_box);add(soundscard,preview_box)
    sound_event=InlineChoice()
    for key,title in GRAFITO_SOUND_EVENTS.items():sound_event.append(key,title)
    sound_event.set_active_id("aviso");preview_box.pack_start(sound_event,True,True,0)
    preview_button=button("Escuchar muestra",klass="gs-primary");preview_box.pack_start(preview_button,False,False,0)
    preview_state={"child":None,"timer":0}
    def check_preview():
        child=preview_state["child"]
        if child is not None and child.poll() is None:return True
        preview_state.update(child=None,timer=0)
        preview_button.set_sensitive(True)
        sound_status.set_text("Reproducción finalizada" if child is not None and child.returncode==0 else "Salida de audio no disponible")
        return False
    def preview_sound(_):
        if preview_state["child"] is not None:return
        if not state["available"] or state["actual"]>100:
            sound_status.set_text("Usa una salida disponible a 100 % o menos para escuchar la muestra.")
            return
        args=grafito_preview_command(sound_style.get_active_id(),sound_event.get_active_id())
        if args is None:sound_status.set_text("Archivo de sonido no disponible en esta imagen.");return
        try:child=subprocess.Popen(args,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        except OSError:sound_status.set_text("No se pudo iniciar el reproductor.");return
        preview_state["child"]=child;preview_button.set_sensitive(False)
        preview_state["timer"]=GLib.timeout_add(120,check_preview);sound_status.set_text("Reproduciendo muestra · ganancia reducida")
    def stop_preview(*_):
        if preview_state["timer"]:GLib.source_remove(preview_state["timer"]);preview_state["timer"]=0
        child=preview_state["child"];preview_state["child"]=None
        # timeout owns its player; terminate sends a bounded cancellation.
        if child is not None and child.poll() is None:
            try:child.terminate()
            except OSError:pass
    preview_button.connect("clicked",preview_sound);win.connect("destroy",stop_preview)
    mixer=card(pages["audio"],"Mezclador de aplicaciones", "Controla un flujo o una salida real; los elementos se actualizan mientras están activos.")
    mix_selector=InlineChoice();add(mixer,mix_selector);mix_selector.set_sensitive(False)
    mix_value=add(mixer,text("Selecciona una aplicación", "gs-mini-value"))
    mix_scale=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,0,100,1);mix_scale.set_draw_value(False);mix_scale.set_hexpand(True);mix_scale.set_sensitive(False);add(mixer,mix_scale)
    mix_mute=add(mixer,button("Silenciar / restaurar flujo"));mix_mute.set_sensitive(False);mix_mute.set_halign(Gtk.Align.START)
    mix_info=add(mixer,text("Los flujos aparecen cuando reproducen audio.","gs-muted"))
    state.update(mix_target=None,mix_entries={},mix_actual=0.0,mix_timer=0,mix_available=False)
    effects=card(pages["audio"],"Efectos PipeWire","Ecualizador real y espacio estereo; no HRTF simulado")
    effect_status=add(effects,text("Consultando filtro.","gs-muted"))
    profiles=InlineChoice();add(effects,profiles)
    for name,title in [("plano","Plano"),("musica","Musica"),("juegos","Juegos"),("peliculas","Peliculas"),("voz","Voz"),("graves","Graves"),("auriculares","Auriculares / crossfeed"),("fuerte","Intensidad con limitador")]:
        profiles.append(name,title)
    profiles.set_sensitive(False)
    controls={}
    effect_dirty=set()
    effect_toggle=Gtk.CheckButton(label="Activar efectos");add(effects,effect_toggle);effect_toggle.set_sensitive(False)
    for key,title,lo,hi,unit in [
        ("graves","Graves (90 Hz)",-6,12," dB"),("cuerpo","Cuerpo (250 Hz)",-12,12," dB"),
        ("medios","Medios (1 kHz)",-12,12," dB"),("presencia","Presencia (3.5 kHz)",-12,12," dB"),
        ("agudos","Agudos (9 kHz)",-12,12," dB"),("amplitud","Amplitud estereo",0,100," %"),
        ("auriculares","Cruce de auriculares",0,100," %"),("intensidad","Intensidad (limitador requerido)",0,12," dB")]:
        row=Gtk.Box(spacing=8)
        name=text(title);name.set_size_request(178,-1);row.pack_start(name,False,False,0)
        control=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,lo,hi,1)
        control.set_draw_value(False);control.set_hexpand(True);control.set_sensitive(False)
        value=text("0"+unit,"gs-mini-value");value.set_size_request(64,-1)
        row.pack_start(control,True,True,0);row.pack_end(value,False,False,0);add(effects,row)
        controls[key]=(control,value,unit)
    apply_eq=add(effects,button("Aplicar ecualizador"));apply_eq.set_sensitive(False)
    add(effects,text("HRTF 3D: no verificado. El cruce de auriculares es un efecto estereo, no auralizacion 3D.","gs-muted"))
    jobs=queue.Queue()
    def run_command(args):
        return subprocess.run([os.environ.get("GRAFITO_AUDIO_HELPER","/usr/local/bin/ultra-sonido"),*args],capture_output=True,text=True,timeout=25,check=True).stdout
    def complete(data,error):
        if state["closed"]:return False
        state["busy"]=False
        if error:
            info.set_text(error)
            state["available"]=False;refresh_gauge()
            scale.set_sensitive(False);mute.set_sensitive(False);boost.set_sensitive(False);selector.set_sensitive(False);profiles.set_sensitive(False)
            effect_toggle.set_sensitive(False);apply_eq.set_sensitive(False)
            mix_selector.set_sensitive(False);mix_scale.set_sensitive(False);mix_mute.set_sensitive(False);state["mix_available"]=False
            for control,_,_ in controls.values():control.set_sensitive(False)
            return False
        state["updating"]=True
        selected=data["seleccionado"]
        roster=[]
        for sink in data["salidas"]:
            channels=" / ".join(sink["channels"])
            roster.append((sink["name"],sink["description"]+(" ("+channels+")" if channels else "")))
        selector.replace(roster,selected)
        selector.set_sensitive(bool(data["salidas"]))
        available=data["disponible"]
        state["available"]=available
        scale.set_sensitive(available);mute.set_sensitive(available);boost.set_sensitive(available)
        if available:
            value,muted=data["volumen"],data["silencio"]
            state["actual"]=value
            audio.set_text(f"{value:.0f} %"+(" / Silenciado" if muted else ""))
            if not state["timer"]:scale.set_value(min(value,500 if boost.get_active() else 100))
            info.set_text("Salida real; el limitador del filtro no protege la amplificacion del dispositivo." if value>100 else "Salida real PipeWire; WirePlumber conserva sus perfiles.")
        else:
            audio.set_text("Nivel no disponible");info.set_text("Selecciona una salida disponible.")
        entries={}
        for kind,source,label in [("aplicacion",data.get("aplicaciones",[]),"App"),("salida",data.get("salidas",[]),"Salida")]:
            for node in source:
                if "id" not in node or "serial" not in node:continue
                target=(kind,str(node["id"]),str(node["serial"]))
                entries[":".join(target)]=(target,label+" · "+str(node.get("description") or node.get("name") or node["id"])[:100])
        if entries!=state["mix_entries"]:
            active=mix_selector.get_active_id();mix_selector.remove_all()
            for k,(_,label) in entries.items():mix_selector.append(k,label)
            if active in entries:mix_selector.set_active_id(active)
            else:
                mix_selector.set_active(-1);state["mix_target"]=None
                if state["mix_timer"]:GLib.source_remove(state["mix_timer"]);state["mix_timer"]=0
            state["mix_entries"]=entries
        mix_selector.set_sensitive(bool(entries));boost.set_sensitive(available or bool(entries))
        response=data.get("_mixer") or {}
        good=bool(state["mix_target"] and response.get("target")==list(state["mix_target"]) and response.get("disponible"))
        state["mix_available"]=good;mix_scale.set_sensitive(good);mix_mute.set_sensitive(good)
        if good:
            v=float(response["volumen"]);state["mix_actual"]=v
            mix_value.set_text(f"{v:.0f} %"+(" / Silenciado" if response.get("silencio") else ""))
            if not state["mix_timer"]:mix_scale.set_value(min(v,500 if boost.get_active() else 100))
            mix_info.set_text("Nivel confirmado por PipeWire.")
        else:
            mix_value.set_text("Sin flujo seleccionado" if not state["mix_target"] else "Consultando nivel…")
            mix_info.set_text("Los flujos pueden desaparecer al cerrar aplicaciones.")
        refresh_gauge()
        effect=data["efectos"]
        profiles.set_sensitive(effect["motor"])
        effect_toggle.set_sensitive(effect["motor"])
        effect_toggle.set_active(effect["activo"])
        for key,(control,value,unit) in controls.items():
            supported=effect["motor"] and (key!="intensidad" or effect["limitador"])
            control.set_sensitive(supported)
            if key not in effect_dirty or not supported:
                effect_dirty.discard(key)
                control.set_value(effect[key])
            value.set_text(f"{control.get_value():.0f}"+unit)
        apply_eq.set_sensitive(bool(effect_dirty) and effect["motor"])
        if effect["perfil"]!="personal":profiles.set_active_id(effect["perfil"])
        else:profiles.set_active(-1)
        effect_status.set_text(effect["mensaje"]+" / Limitador: "+("presente" if effect["limitador"] else "no disponible"))
        state["updating"]=False
        return False
    def worker():
        while True:
            job=jobs.get()
            if job is None:return
            commands,target=job
            try:
                if commands:run_command(commands)
                data=json.loads(run_command(["audio-estado"]))
                if target:
                    try:
                        level=json.loads(run_command(["audio-nivel",*target,"estado"]))
                        level["target"]=list(target);data["_mixer"]=level
                    except (OSError,ValueError,subprocess.SubprocessError):data["_mixer"]={}
                GLib.idle_add(complete,data,None)
            except (OSError,ValueError,subprocess.SubprocessError):
                GLib.idle_add(complete,None,"Audio: cambio no confirmado o servicio no disponible.")
    threading.Thread(target=worker,daemon=True).start()
    def request(args=None):
        if state["closed"]:return False
        state["busy"]=True;jobs.put((args,state["mix_target"]))
        return True
    def poll():
        if stack.get_visible_child_name() in ("audio","sounds") and not state["busy"] and not state["timer"] and not state["mix_timer"]:request()
        return not state["closed"]
    def set_volume():
        if state["busy"]:return True
        state["timer"]=0
        cap=500 if boost.get_active() else 100
        value=max(0,min(cap,scale.get_value()))
        request(["maestro","valor",str(round(value))]+(["amplificar"] if boost.get_active() else []))
        return False
    def changed(_):
        if state["updating"] or not state["available"]:return
        if state["timer"]:GLib.source_remove(state["timer"])
        state["timer"]=GLib.timeout_add(120,set_volume)
    def boost_changed(_):
        if state["updating"]:return
        if state["timer"]:GLib.source_remove(state["timer"]);state["timer"]=0
        if state["mix_timer"]:GLib.source_remove(state["mix_timer"]);state["mix_timer"]=0
        state["updating"]=True
        if boost.get_active():
            dialog=Gtk.MessageDialog(transient_for=win,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.NONE,text="¿Habilitar amplificación profesional?")
            dialog.format_secondary_text("El 500 % puede producir un nivel peligroso, distorsión o daño en los altavoces. Escucha primero a un nivel bajo. El desbloqueo no cambia el volumen por sí solo. El limitador del EQ no protege necesariamente la ganancia final de hardware.")
            dialog.add_buttons("Cancelar",Gtk.ResponseType.CANCEL,"Habilitar manualmente",Gtk.ResponseType.OK)
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            allowed=dialog.run()==Gtk.ResponseType.OK;dialog.destroy()
            if not allowed:boost.set_active(False)
        cap=500 if boost.get_active() else 100
        scale.set_range(0,cap);scale.set_value(min(cap,state["actual"]))
        mix_scale.set_range(0,cap);mix_scale.set_value(min(cap,state["mix_actual"]));state["updating"]=False
        if boost.get_active():info.set_text("Amplificación desbloqueada para esta ventana. Empieza con volumen moderado.")
    scale.connect("value-changed",changed);boost.connect("toggled",boost_changed)
    mute.connect("clicked",lambda _:request(["maestro","silencio"]) if not state["busy"] else None)
    def select_mix(_):
        if state["updating"]:return
        if state["mix_timer"]:GLib.source_remove(state["mix_timer"]);state["mix_timer"]=0
        key=mix_selector.get_active_id();entry=state["mix_entries"].get(key)
        state["mix_target"]=entry[0] if entry else None;state["mix_available"]=False
        mix_scale.set_sensitive(False);mix_mute.set_sensitive(False)
        if not state["busy"] and entry:request()
    def set_mix_volume():
        if state["busy"]:return True
        state["mix_timer"]=0;target=state["mix_target"]
        if target and state["mix_available"]:
            cap=500 if boost.get_active() else 100
            request(["audio-nivel",*target,"valor",str(round(max(0,min(cap,mix_scale.get_value()))))]+(["amplificar"] if boost.get_active() else []))
        return False
    def changed_mix(_):
        if state["updating"] or not state["mix_available"]:return
        if state["mix_timer"]:GLib.source_remove(state["mix_timer"])
        state["mix_timer"]=GLib.timeout_add(180,set_mix_volume)
    mix_selector.connect("changed",select_mix);mix_scale.connect("value-changed",changed_mix)
    mix_mute.connect("clicked",lambda _:request(["audio-nivel",*state["mix_target"],"silencio"]) if state["mix_target"] and state["mix_available"] and not state["busy"] else None)
    def select_output(_):
        selected=selector.get_active_id()
        if selected and not state["updating"] and not state["busy"]:
            if state["timer"]:GLib.source_remove(state["timer"]);state["timer"]=0
            request(["salida",selected])
    def profile_selected(_):
        chosen=profiles.get_active_id()
        if chosen and not state["updating"] and not state["busy"]:
            effect_dirty.clear();request(["perfil",chosen])
    def effect_toggle_changed(_):
        if not state["updating"] and not state["busy"]:request(["activar" if effect_toggle.get_active() else "desactivar"])
    def eq_changed(control,key):
        _,value,unit=controls[key];value.set_text(f"{control.get_value():.0f}"+unit)
        if not state["updating"]:
            effect_dirty.add(key);apply_eq.set_sensitive(True)
    def eq_apply(_):
        if state["busy"] or not effect_dirty:return
        args=[key+"="+str(controls[key][0].get_value()) for key in sorted(effect_dirty) if controls[key][0].get_sensitive()]
        if args:
            effect_dirty.clear();apply_eq.set_sensitive(False);request(["mezcla",*args])
    effect_toggle.connect("toggled",effect_toggle_changed)
    for key,(control,_,_) in controls.items():control.connect("value-changed",eq_changed,key)
    apply_eq.connect("clicked",eq_apply)
    selector.connect("changed",select_output);profiles.connect("changed",profile_selected)
    def close(_):
        state["closed"]=True
        for key in ("timer","mix_timer"):
            if state[key]:GLib.source_remove(state[key]);state[key]=0
        jobs.put(None)
    win.connect("destroy",close);stack.connect("notify::visible-child-name",lambda *_:poll());GLib.timeout_add_seconds(2,poll)
    for title,keys in [
        ("Ventanas",[("Super + Q","Cerrar aplicación"),("Alt + Tab","Cambiar ventana"),("Super + Numpad","Acomodar por posición"),("Super + número","Cambiar espacio"),("Super + Alt + F11","Pantalla completa"),("Super + J","Biblioteca de juegos"),("Super + F10","Juegos en vivo"),("Super + F11","Diagnóstico de juego"),("Super + Shift + número","Mover ventana a espacio")]),
        ("Escritorio",[("Super + Enter","Terminal"),("Super + E","Archivos"),("Super + B","Brave"),("Super + I","Configuración"),("Super + Shift + A","Alternar efectos visuales"),("Super + S / Impr Pant","Captura de pantalla"),("Alt + Impr Pant","Capturar ventana enfocada"),("Super + .","Emoji y símbolos"),("Super + V","Historial del portapapeles"),("Ctrl + V","Pegar en la aplicación"),("Super + Esc","Tareas del sistema"),("Super + Shift + M","Volver al menú")])]:
        c=card(pages["help"],title)
        for key,desc in keys:
            row=Gtk.Box(spacing=12);k=text(key,"gs-kicker");k.set_size_request(171,-1);row.pack_start(k,False,False,0);row.pack_start(text(desc),True,True,0);add(c,row)
    add(pages["help"],text("Al maximizar, acerca el puntero al borde para mostrar panel y dock.","gs-muted"))
    test_page=os.environ.get("GRAFITO_TEST_SETTINGS_PAGE", "display") if os.environ.get("GRAFITO_TEST_INPUT")=="1" else "home"
    win.show_all();select(test_page if test_page in pages else "home");nav_search.grab_focus();Gtk.main()

def control_center():
    """On-demand quick controls: no fake switches, no periodic polling."""
    import threading,math
    win,outer=real_window("Grafito / Controles")
    win.set_default_size(860,510)
    head=Gtk.Box(spacing=9);head.get_style_context().add_class("grafito-control-head")
    words=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=4)
    title=Gtk.Label(label="Centro de control");title.set_xalign(0);title.get_style_context().add_class("grafito-section-title")
    subtitle=Gtk.Label(label="Acciones de la sesión · ULTRA");subtitle.set_xalign(0);subtitle.get_style_context().add_class("grafito-muted")
    words.pack_start(title,False,False,0);words.pack_start(subtitle,False,False,0);head.pack_start(words,True,True,0)
    refresh=Gtk.Button(label="Actualizar");head.pack_end(refresh,False,False,0);outer.pack_start(head,False,False,0)
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.AUTOMATIC,Gtk.PolicyType.AUTOMATIC)
    outer.pack_start(scroll,True,True,0)
    body=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12);body.set_valign(Gtk.Align.START);scroll.add(body)
    lanes=Gtk.Box(spacing=12);body.pack_start(lanes,False,False,0)
    left=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=8);right=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=8)
    lanes.pack_start(left,True,True,0);lanes.pack_start(right,True,True,0);lanes.set_homogeneous(True)
    def resize_panel(_,allocation):
        vertical=allocation.width<635
        direction=Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL
        if lanes.get_orientation()!=direction:lanes.set_orientation(direction);lanes.set_homogeneous(not vertical)
    scroll.connect("size-allocate",resize_panel)
    def text(value,cls=None):
        label=Gtk.Label(label=value);label.set_xalign(0);label.set_line_wrap(True)
        if cls:label.get_style_context().add_class(cls)
        return label
    def add(box,w):
        box.pack_start(w,False,False,0);return w
    def card(col,name):
        b=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=8);b.get_style_context().add_class("grafito-control-card")
        add(b,text(name,"grafito-kicker"));add(col,b);return b
    volume=card(left,"AUDIO · SALIDA MAESTRA")
    actual=add(volume,text("Consultando…","grafito-control-value"))
    gain=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,0,100,1);gain.set_draw_value(False);gain.set_value(0);gain.set_hexpand(True);add(volume,gain)
    desired=add(volume,text("La ganancia profesional se controla en Ajustes.","grafito-muted"))
    audio_buttons=Gtk.Box(spacing=6);add(volume,audio_buttons)
    mute=Gtk.Button(label="Silenciar / restaurar");apply=Gtk.Button(label="Aplicar nivel");audio_buttons.pack_start(mute,True,True,0);audio_buttons.pack_start(apply,True,True,0)
    notify=card(right,"CONCENTRACIÓN")
    dnd_state=add(notify,text("Consultando avisos…","grafito-muted"));dnd=Gtk.Button(label="No molestar");add(notify,dnd)
    display=card(right,"PANTALLA")
    add(display,text(os.environ.get("GRAFITO_ACTUAL_MODE","Modo no informado"),"grafito-control-value"))
    add(display,text("Resolución y frecuencia se cambian desde Ajustes.","grafito-muted"))
    quick=card(body,"ABRIR")
    row=Gtk.Box(spacing=6);add(quick,row)
    settings_btn=Gtk.Button(label="Ajustes");monitor_btn=Gtk.Button(label="Equipo");games_btn=Gtk.Button(label="Juegos")
    for b in (settings_btn,monitor_btn,games_btn):row.pack_start(b,True,True,0)
    status=add(left,text("Los controles consultan servicios reales.","grafito-muted"))
    state={"busy":False,"closed":False,"audio":False,"dnd":None,"updating":False}
    for b in (gain,mute,apply,dnd):b.set_sensitive(False)
    def launch(_,code):
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as sk:
                sk.sendto(bytes([code]),str(Path(os.environ["XDG_RUNTIME_DIR"])/"grafito-actions"))
            win.destroy()
        except (OSError,KeyError):status.set_text("El lanzador no está disponible en esta sesión.")
    settings_btn.connect("clicked",launch,4);monitor_btn.connect("clicked",launch,6);games_btn.connect("clicked",launch,0x65)
    def audio_delta(_):
        if not state["updating"]:desired.set_text(f"Nivel propuesto: {gain.get_value():.0f} % · pulsa Aplicar.")
    gain.connect("value-changed",audio_delta)
    def request(action,value=None):
        if state["busy"] or state["closed"]:return
        state["busy"]=True;refresh.set_sensitive(False)
        for b in (gain,mute,apply,dnd):b.set_sensitive(False)
        def worker():
            result={"audio":None,"dnd":None,"audio_error":None,"dnd_error":None}
            helper=os.environ.get("GRAFITO_AUDIO_HELPER","/usr/local/bin/ultra-sonido")
            try:
                if action=="mute":
                    subprocess.run([helper,"maestro","silencio"],capture_output=True,text=True,timeout=5,check=True)
                if action=="gain":
                    if not isinstance(value,int) or not 0<=value<=100:raise ValueError("ganancia inválida")
                    subprocess.run([helper,"maestro","valor",str(value)],capture_output=True,text=True,timeout=5,check=True)
                r=subprocess.run([helper,"audio-estado"],capture_output=True,text=True,timeout=5,check=True)
                data=json.loads(r.stdout)
                if data.get("disponible"):
                    v=float(data["volumen"])
                    if not math.isfinite(v) or not 0<=v<=500:raise ValueError("ganancia no válida")
                    if not isinstance(data["silencio"],bool):raise ValueError("silencio no válido")
                    result["audio"]=(v,data["silencio"])
            except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):result["audio_error"]="Salida de audio no disponible"
            try:
                if action=="dnd" and isinstance(value,bool):
                    subprocess.run(["/usr/bin/makoctl","mode","-a" if value else "-r","do-not-disturb"],capture_output=True,text=True,timeout=2,check=True)
                r=subprocess.run(["/usr/bin/makoctl","mode"],capture_output=True,text=True,timeout=2,check=True)
                result["dnd"]="do-not-disturb" in r.stdout.split()
            except (OSError,subprocess.SubprocessError):result["dnd_error"]="Servicio de avisos no disponible"
            GLib.idle_add(done,result)
        threading.Thread(target=worker,daemon=True,name="grafito-quick-control").start()
    def done(result):
        if state["closed"]:return False
        state["busy"]=False;state["updating"]=True;refresh.set_sensitive(True)
        audio=result["audio"];state["audio"]=audio is not None
        if audio is not None:
            v,muted=audio;actual.set_text(f"{v:.0f} %"+(" · Silenciado" if muted else ""))
            gain.set_value(min(v,100));desired.set_text("Nivel real confirmado · Ajustes admite amplificación explícita.")
            mute.set_label("Restaurar sonido" if muted else "Silenciar")
        else:actual.set_text("No disponible");desired.set_text(result["audio_error"] or "No hay salida seleccionada.")
        for b in (gain,mute,apply):b.set_sensitive(state["audio"])
        state["dnd"]=result["dnd"];dnd.set_sensitive(isinstance(state["dnd"],bool))
        if state["dnd"] is None:dnd_state.set_text(result["dnd_error"] or "Modo desconocido")
        else:dnd_state.set_text("No molestar activo" if state["dnd"] else "Avisos activos")
        dnd.set_label("Volver a avisos" if state["dnd"] else "No molestar")
        state["updating"]=False;return False
    refresh.connect("clicked",lambda _:request("refresh"))
    mute.connect("clicked",lambda _:request("mute") if state["audio"] else None)
    apply.connect("clicked",lambda _:request("gain",round(gain.get_value())) if state["audio"] else None)
    dnd.connect("clicked",lambda _:request("dnd",not state["dnd"]) if isinstance(state["dnd"],bool) else None)
    win.connect("destroy",lambda _:state.update(closed=True))
    win.show_all();request("refresh");Gtk.main()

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

def monitor_cpu(text, previous):
    """Return interval utilization, never guess a first or invalid sample."""
    row=text.split()
    if len(row)<9 or row[0]!="cpu":
        raise ValueError("cpu counters")
    values=[int(x) for x in row[1:9]]
    if min(values)<0:
        raise ValueError("negative cpu counter")
    total=sum(values); idle=values[3]+values[4]
    now=(total,idle)
    if previous is None:
        return None,now
    elapsed=total-previous[0]; idle_delta=idle-previous[1]
    if elapsed<=0 or not 0<=idle_delta<=elapsed:
        return None,now
    return 100*(elapsed-idle_delta)/elapsed,now

def monitor_memory(text):
    found={}
    for line in text.splitlines():
        key,_,value=line.partition(":")
        if key in ("MemTotal","MemAvailable"):
            fields=value.split()
            if len(fields)!=2 or fields[1]!="kB":
                raise ValueError("memory units")
            found[key]=int(fields[0])
    total=found["MemTotal"];available=found["MemAvailable"]
    if total<=0 or not 0<=available<=total:
        raise ValueError("memory counters")
    return total-available,total

def monitor_gpu(text):
    # Exactly one GPU, no ambiguous aggregation across adapters.
    rows=text.strip().splitlines()
    if len(rows)!=1:
        raise ValueError("GPU unavailable or ambiguous")
    fields=[int(x.strip()) for x in rows[0].split(",")]
    if len(fields)!=4:
        raise ValueError("GPU fields")
    used,total,load,temp=fields
    if not 0<=used<=total or total<1 or not 0<=load<=100 or not -40<=temp<=150:
        raise ValueError("GPU counters")
    return used,total,load,temp

def monitor_sample(previous,slow,pid):
    """All procfs/driver queries run outside the GTK and compositor threads."""
    result={"cpu":None,"memory":None}
    try:
        with Path("/proc/stat").open() as f:
            result["cpu"],previous=monitor_cpu(f.readline(),previous)
    except (OSError,ValueError):
        previous=None
    try:
        result["memory"]=monitor_memory(Path("/proc/meminfo").read_text())
    except (OSError,ValueError,KeyError):
        pass
    if slow:
        result.update(gpu=None,pss=None)
        if pid.isdigit() and int(pid)>1:
            try:
                line=next(x for x in Path("/proc",pid,"smaps_rollup").read_text().splitlines() if x.startswith("Pss:"))
                pss=int(line.split()[1])
                if pss>=0: result["pss"]=pss
            except (OSError,StopIteration,ValueError,IndexError):
                pass
        try:
            r=subprocess.run(["/usr/bin/nvidia-smi","--query-gpu=memory.used,memory.total,utilization.gpu,temperature.gpu","--format=csv,noheader,nounits"],capture_output=True,text=True,timeout=0.6)
            if r.returncode==0: result["gpu"]=monitor_gpu(r.stdout)
        except (OSError,ValueError,subprocess.TimeoutExpired):
            pass
    return result,previous

def monitor():
    import threading, time
    win,outer=real_window("Grafito / Equipo")
    win.set_default_size(1000,640)
    win.get_style_context().add_class("grafito-equipo")
    outer.get_children()[0].get_style_context().add_class("eq-title")
    skin=Gtk.CssProvider()
    skin.load_from_data(b"""
    window.grafito-equipo,.grafito-equipo viewport {background:#0b0f17;color:#eaedf5;}
    .grafito-equipo .eq-title {background:#141a27;padding:7px 13px;border:1px solid #30394c;border-radius:13px;}
    .grafito-equipo .eq-hero {background-image:linear-gradient(to bottom right,#1b3441,#22263b 60%,#191b2d);border:1px solid #39546a;border-radius:20px;padding:18px;}
    .grafito-equipo .eq-card {background-image:linear-gradient(to bottom right,#1b2230,#141a25);border:1px solid #303b50;border-radius:18px;padding:16px;}
    .grafito-equipo .eq-heading {font-size:28px;font-weight:bold;color:#edf4ff;}
    .grafito-equipo .eq-kicker {font-size:11px;font-weight:bold;color:#79dce4;}
    .grafito-equipo .eq-muted {font-size:12px;color:#a9b7c9;}
    .grafito-equipo .eq-value {font-size:28px;font-weight:bold;color:#e5f7ff;}
    .grafito-equipo .eq-purple {color:#d1baff;}
    .grafito-equipo .eq-state {font-size:12px;color:#9cdbe0;}
    .grafito-equipo progressbar trough {background:#0d121c;border:1px solid #333e52;border-radius:5px;min-height:7px;}
    .grafito-equipo progressbar progress {background:#75d6df;border:0;border-radius:4px;min-height:7px;}
    .grafito-equipo .eq-ram progressbar progress,.grafito-equipo .eq-vram progressbar progress {background:#b39be9;}
    .grafito-equipo button {padding:7px 12px;border-radius:9px;}
    window.grafito-equipo.grafito-fluent-native,.grafito-fluent-native.grafito-equipo viewport {background:#202124;}
    .grafito-equipo.grafito-fluent-native .eq-title {background:#202124;border:0;border-bottom:1px solid #343537;border-radius:0;}
    .grafito-equipo.grafito-fluent-native .eq-card {background:#2b2c2f;border:1px solid #3b3c40;border-radius:8px;padding:14px;}
    .grafito-equipo.grafito-fluent-native .eq-hero {background:#2e3034;border:1px solid #414348;border-radius:9px;padding:15px;}
    .grafito-equipo.grafito-fluent-native .eq-value {color:#e4f5fb;font-size:26px;}
    .grafito-equipo.grafito-fluent-native progressbar trough {background:#45474c;border:0;min-height:5px;}
    .grafito-equipo.grafito-fluent-native progressbar progress {background:#72d2ed;}
    .grafito-equipo.grafito-fluent-native .eq-ram progressbar progress,.grafito-equipo.grafito-fluent-native .eq-vram progressbar progress {background:#b5a4dc;}
    window.grafito-equipo.grafito-nacar-native {background-image:linear-gradient(125deg,#202735,#161c28 60%,#262a3b);}
    .grafito-nacar-native.grafito-equipo viewport {background:transparent;}
    .grafito-equipo.grafito-nacar-native .eq-title {background:transparent;border:0;border-bottom:1px solid #3e4758;border-radius:0;padding:4px;}
    .grafito-equipo.grafito-nacar-native .eq-hero {background:#232d3a;border:1px solid #3d4b5c;border-radius:10px;padding:14px;}
    .grafito-equipo.grafito-nacar-native .eq-card {background:#252e3a;border:1px solid #3a485a;border-radius:9px;padding:14px;}
    .grafito-equipo.grafito-nacar-native .eq-value {color:#e1ebff;font-size:29px;}
    .grafito-equipo.grafito-nacar-native .eq-kicker {color:#abd6e7;}
    .grafito-equipo.grafito-nacar-native .eq-muted {color:#b5bfd1;}
    .grafito-equipo.grafito-nacar-native progressbar trough {background:#48546a;border:0;min-height:6px;border-radius:5px;}
    .grafito-equipo.grafito-nacar-native progressbar progress {background:#94bed6;border-radius:5px;}
    .grafito-equipo.grafito-nacar-native .eq-ram progressbar progress,.grafito-equipo.grafito-nacar-native .eq-vram progressbar progress {background:#b1a3d4;}
    .grafito-equipo.grafito-nacar-native .eq-title button.grafito-control-close {background:#ed8388;color:#401d25;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
    .grafito-equipo.grafito-nacar-native .eq-title button.grafito-control-min {background:#e8bd73;color:#4a381c;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
    .grafito-equipo.grafito-nacar-native .eq-title button.grafito-control-max {background:#91d2ad;color:#254734;border:0;border-radius:11px;padding:0;min-width:20px;min-height:20px;}
    .grafito-equipo.grafito-nacar-native .eq-title button:hover {border:1px solid #eaf2fc;}
    """)
    Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),skin,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION+1)
    def styled(w,cls):
        w.get_style_context().add_class(cls);return w
    def vertical(gap=6):
        return Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=gap)
    def label(value,cls):
        w=Gtk.Label(label=value);w.set_xalign(0);w.set_line_wrap(True);w.set_max_width_chars(58)
        return styled(w,cls)
    def add(box,w):
        box.pack_start(w,False,False,0);return w
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
    outer.pack_start(scroll,True,True,0)
    content=vertical(14);content.set_border_width(8);content.set_valign(Gtk.Align.START);scroll.add(content)
    hero=styled(Gtk.Box(spacing=18),"eq-hero");add(content,hero)
    left=vertical(4);hero.pack_start(left,True,True,0)
    add(left,label("GRAFITO / CABINA","eq-kicker"));add(left,label("Equipo","eq-heading"))
    add(left,label("Recursos en directo · sesión Vulkan / DRM-KMS","eq-muted"))
    statebox=vertical(6);statebox.set_valign(Gtk.Align.CENTER);hero.pack_end(statebox,False,False,0)
    state_label=add(statebox,label("Preparando muestra…","eq-state"))
    pause=Gtk.Button(label="Pausar monitor");add(statebox,pause)
    grid=Gtk.Grid(column_spacing=12,row_spacing=12,column_homogeneous=True)
    add(content,grid)
    def metric(title,desc,at,ac=None):
        box=styled(vertical(9),"eq-card")
        if ac:styled(box,ac)
        add(box,label(title,"eq-kicker"))
        val=add(box,label("—","eq-value"))
        bar=Gtk.ProgressBar();bar.set_fraction(0);add(box,bar);bar.hide()
        caption=add(box,label(desc,"eq-muted"))
        grid.attach(box,at%2,at//2,1,1)
        return val,bar,caption
    cpu=metric("CPU","Uso global entre muestras",0)
    ram=metric("MEMORIA RAM","Ocupada frente a disponible",1,"eq-ram")
    gpu=metric("GPU","Carga y temperatura NVIDIA",2)
    vram=metric("MEMORIA GRÁFICA","VRAM asignada por el controlador",3,"eq-vram")
    detail=styled(vertical(8),"eq-card");add(content,detail)
    add(detail,label("SESIÓN / DETALLES","eq-kicker"))
    details=Gtk.Grid(column_spacing=24,row_spacing=6,column_homogeneous=True);add(detail,details)
    def info(title,value,at):
        b=vertical(3);add(b,label(title,"eq-muted"))
        v=add(b,label(value,"eq-state"));v.set_selectable(True)
        details.attach(b,at%2,at//2,1,1);return v
    pss=info("Grafito · PSS","—",0)
    info("Pantalla · modo informado",os.environ.get("GRAFITO_ACTUAL_MODE","No disponible"),1)
    info("Kernel",os.uname().release,2)
    info("Presentación","DRM-KMS · bypass no inferido",3)
    add(content,label("CPU/RAM: /proc · GPU/VRAM: nvidia-smi · PSS: smaps_rollup. Se mide el sistema, no los FPS del juego.","eq-muted"))
    def paint(parts,value,fraction,caption):
        v,bar,cap=parts
        v.set_text(value);cap.set_text(caption)
        if fraction is None:bar.hide()
        else:bar.set_fraction(max(0.,min(1.,fraction)));bar.show()
    def clear():
        for parts,desc in ((cpu,"Esperando intervalo"),(ram,"Esperando muestra"),(gpu,"Esperando consulta"),(vram,"Esperando consulta")):
            paint(parts,"—",None,desc)
        pss.set_text("—")
    active={"busy":False,"paused":False,"mapped":False,"closed":False,"generation":0,
            "previous":None,"slow_at":0.,"timer":None}
    pid=os.environ.get("GRAFITO_COMPOSITOR_PID","")
    def apply(generation,result,previous,slow):
        active["busy"]=False
        if active["closed"] or generation!=active["generation"] or not active["mapped"] or active["paused"]:
            return False
        active["previous"]=previous
        c=result["cpu"]
        paint(cpu,"—" if c is None else f"{c:.1f} %",None if c is None else c/100,"Esperando intervalo" if c is None else "Uso global entre muestras")
        mem=result["memory"]
        if mem:
            used,total=mem
            paint(ram,f"{used/1048576:.2f} GiB",used/total,f"de {total/1048576:.2f} GiB · {100*used/total:.1f} %")
        else:paint(ram,"—",None,"Métrica no disponible")
        if slow:
            active["slow_at"]=time.monotonic()
            g=result["gpu"]
            if g:
                used,total,load,temp=g
                paint(gpu,f"{load} %",load/100,f"Temperatura: {temp} °C")
                paint(vram,f"{used/1024:.2f} GiB",used/total,f"de {total/1024:.2f} GiB")
            else:
                paint(gpu,"—",None,"GPU no disponible o ambigua")
                paint(vram,"—",None,"Métrica no disponible")
            p=result["pss"];pss.set_text("No disponible" if p is None else f"{p/1024:.1f} MiB · memoria proporcional")
        state_label.set_text("Actualizado · "+time.strftime("%H:%M:%S"))
        return False
    def tick():
        if not active["mapped"] or active["paused"] or active["closed"] or active["busy"]:return True
        active["busy"]=True
        generation=active["generation"]; previous=active["previous"];slow=time.monotonic()-active["slow_at"]>=6 or active["slow_at"]==0
        def worker():
            result,prior=monitor_sample(previous,slow,pid)
            GLib.idle_add(apply,generation,result,prior,slow)
        threading.Thread(target=worker,daemon=True,name="grafito-equipo-sample").start()
        return True
    def invalidate():
        active["generation"]+=1;active["previous"]=None;active["slow_at"]=0.
    def stop_timer():
        if active["timer"] is not None:
            GLib.source_remove(active["timer"]);active["timer"]=None
    def start_timer():
        if active["timer"] is None:
            tick();active["timer"]=GLib.timeout_add_seconds(2,tick)
    def on_map(*_):
        active["mapped"]=True
        if not active["paused"]:
            clear();state_label.set_text("Preparando muestra…");start_timer()
    def on_unmap(*_):
        active["mapped"]=False;invalidate();stop_timer()
    def on_pause(_):
        active["paused"]=not active["paused"];invalidate();stop_timer();clear()
        pause.set_label("Reanudar monitor" if active["paused"] else "Pausar monitor")
        state_label.set_text("Muestreo pausado" if active["paused"] else "Preparando muestra…")
        if not active["paused"] and active["mapped"]:start_timer()
    def on_destroy(*_):
        active["closed"]=True;invalidate();stop_timer()
    pause.connect("clicked",on_pause);win.connect("map",on_map);win.connect("unmap",on_unmap);win.connect("destroy",on_destroy)
    win.show_all();clear();Gtk.main()

# Each entry preserves the complete Unicode sequence, including VS16 and ZWJ.
EMOJI = [
    ("\U0001f600","sonrisa feliz"), ("\U0001f602","risa lagrimas"),
    ("\U0001f60e","gafas genial"), ("\U0001f60d","corazones amor"),
    ("\U0001f914","pensar duda"), ("\U0001f62d","llorar tristeza"),
    ("\U0001f44d","pulgar arriba"), ("\U0001f44d\U0001f3fd","pulgar piel media"),
    ("\U0001f44f","aplausos"), ("\U0001f525","fuego"),
    ("\u2764\ufe0f","corazon rojo"), ("\u2728","brillos"),
    ("\U0001f680","cohete"), ("\U0001f4bb","computadora"),
    ("\U0001f469\u200d\U0001f4bb","programadora"),
    ("\U0001f468\u200d\U0001f4bb","programador"),
    ("\U0001f3ae","juegos"), ("\U0001f3b5","musica"),
    ("\U0001f1f5\U0001f1ea","bandera Peru"),
    ("\U0001f30e","mundo"), ("\u2705","correcto"),
    ("\u26a0\ufe0f","advertencia"), ("\u274c","error"),
    ("\U0001f389","fiesta"), ("\U0001f9e0","cerebro"),
    ("\U0001f4c1","carpeta"), ("\U0001f4f7","camara"),
    ("\u2600\ufe0f","sol"), ("\U0001f319","luna"),
]
SYMBOLS = [("\u2190","izquierda"),("\u2192","derecha"),("\u2191","arriba"),
    ("\u2193","abajo"),("\u2713","marca"),("\u00b7","punto"),
    ("\u00b0","grado"),("\u03c0","pi"),("\u00b1","mas menos"),("\u2260","distinto")]

def emoji_picker():
    win,box=real_window("Grafito / Emoji y simbolos")
    win.set_default_size(690,540)
    label=Gtk.Label(label="Busca, elige y pega con Ctrl+V. El texto conserva su secuencia Unicode.")
    label.set_xalign(0);label.set_line_wrap(True);label.get_style_context().add_class("grafito-emoji-status");box.pack_start(label,False,False,0)
    search=Gtk.SearchEntry();search.set_placeholder_text("Buscar emoji o simbolo")
    box.pack_start(search,False,False,0)
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
    grid=Gtk.FlowBox();grid.set_selection_mode(Gtk.SelectionMode.NONE)
    grid.set_homogeneous(True);grid.set_min_children_per_line(4);grid.set_max_children_per_line(6)
    grid.set_row_spacing(6);grid.set_column_spacing(6)
    clipboard=Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
    def copy(_,value):
        clipboard.set_text(value,-1)
        label.set_text("Copiado: "+value+"  |  Alt+Tab y Ctrl+V. Mantén abierta esta ventana hasta pegar.")
    entries={}
    def populate(items,emoji):
        for ch,name in items:
            b=Gtk.Button();b.set_tooltip_text(name);b.set_size_request(86,64);b.get_style_context().add_class("grafito-emoji-tile")
            content=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=3)
            glyph=Gtk.Label(label=ch)
            glyph.override_font(Pango.FontDescription.from_string("Noto Color Emoji 24" if emoji else "Sans 24"))
            desc=Gtk.Label(label=name);desc.set_max_width_chars(11);desc.set_ellipsize(Pango.EllipsizeMode.END)
            content.pack_start(glyph,True,True,0);content.pack_start(desc,False,False,0);b.add(content)
            b.connect("clicked",copy,ch);grid.add(b);entries[b]=(ch,name)
    populate(EMOJI,True);populate(SYMBOLS,False)
    grid.set_filter_func(lambda row,*_: any(search.get_text().casefold() in value.casefold() for value in entries[row.get_child()]))
    search.connect("search-changed",lambda *_:grid.invalidate_filter())
    scroll.add(grid);box.pack_start(scroll,True,True,0)
    win.show_all();Gtk.main()

# Use a real installed desktop entry icon first, then a themed symbolic icon.
# Never show a broken image; leave the readable app name when no asset exists.
APP_ICONS={
  3:(("Alacritty.desktop","alacritty.desktop"),"utilities-terminal"),
  2:(("thunar.desktop","Thunar.desktop"),"system-file-manager"),
  5:(("brave-browser.desktop","com.brave.Browser.desktop"),"web-browser"),
  1:((),"accessories-text-editor"),4:((),"preferences-system"),
  6:((),"utilities-system-monitor"),8:((),"help-browser"),0x40:((),"face-smile"),0x41:(("steam.desktop",),"applications-games"),
  0x50:(("discord.desktop","discord-arch-electron.desktop"),"internet-chat"),
  0x51:(("heronite.desktop","org.heronite.Heronite.desktop"),"applications-games"),
  0x52:((),"system-search"),0x53:(("thunar.desktop","Thunar.desktop"),"system-file-manager"),
  0x54:((),"folder"),0x55:((),"drive-harddisk"),0x56:((),"drive-removable-media"),
  0x57:((),"folder-documents"),0x58:(("brave-browser.desktop",),"web-browser"),
  0x59:((),"edit-paste"),0x5a:((),"system-shutdown"),0x5b:((),"applications-games"),
  0x5c:((),"utilities-system-monitor"),0x5d:((),"multimedia-volume-control"),
  0x65:((),"applications-games"),0x66:((),"document-open-recent"),0x67:((),"utilities-system-monitor"),0x68:((),"folder-remote"),

}
def native_launcher_glyph(code):
    """Original, deterministic fallback for missing icon themes or desktop entries."""
    glyph,accent={
      3:("M10 12L17 19 10 26M20 26H29","#82cbef"),
      2:("M7 15V11H19L23 15H32V29H7Z","#edbd65"),
      5:("M20 7A13 13 0 1 0 20 33A13 13 0 1 0 20 7M8 20H32M20 7Q9 20 20 33M20 7Q31 20 20 33","#81cfe3"),
      1:("M12 7H25L31 13V32H12ZM25 7V14H31M17 19H26M17 24H26","#c3b0f0"),
      4:("M8 12H32M8 20H32M8 28H32M15 8V16M25 16V24M18 24V32","#84c9e5"),
      6:("M7 23H12L16 13 21 29 25 19H33","#80e0ba"),
      0x40:("M20 7A13 13 0 1 0 20 33A13 13 0 1 0 20 7M13 17H14M26 17H27M13 24Q20 30 27 24","#f0ca70"),
      0x41:("M8 16Q8 10 14 10H26Q32 10 32 17L34 28Q33 32 29 31L23 25H17L11 31Q7 32 6 28ZM11 18H19M15 14V22M26 17H27M29 21H30","#9fb3ed"),
      0x51:("M7 8V32M33 8V32M7 20H33M13 8V32M27 8V32","#d1a4ec"),
      8:("M20 6A14 14 0 1 0 20 34A14 14 0 1 0 20 6M15 15Q16 10 21 11Q26 11 26 16Q26 19 20 22V24M20 29H20.5","#aabde4"),
      0x52:("M17 7A10 10 0 1 0 17 27A10 10 0 1 0 17 7M24 24L33 33","#9cd4ef"),
      0x53:("M7 15V11H19L23 15H32V29H7ZM13 21H26","#e6c683"),
      0x54:("M7 15V11H19L23 15H32V29H7ZM14 21L18 17 22 21 18 25Z","#c8b8ea"),
      0x55:("M7 10H33V29H7ZM7 23H33M12 26H13M17 26H18","#84c5b5"),
      0x56:("M16 9H24V15H16ZM14 15H26V31H14ZM18 9V12M22 9V12","#9ccbe8"),
      0x57:("M20 7A6 6 0 1 0 20 19A6 6 0 1 0 20 7M8 33V28Q8 23 20 23Q32 23 32 28V33Z","#b8adeb"),
      0x58:("M7 10H33V28H7ZM10 14H24V24H10ZM27 15H30M27 19H30M27 23H30M13 28V32M27 28V32","#8acee1"),
      0x5a:("M20 5V19M15 10A13 13 0 1 0 25 10","#e1a7a7"),
      0x5b:("M8 9H32V28H8ZM16 15L25 20 16 25ZM15 32H25","#97d4e5"),
      0x5c:("M8 10H32V30H8ZM13 14H25V26H13ZM28 14V26M10 33H30","#8ed0bf"),
      0x62:("M7 20H13L16 10 22 30 26 16 29 20H34M7 32H33","#7ddfba"),
      0x63:("M11 33V7M12 9Q17 5 22 9T33 9V23Q28 27 22 23T12 23","#ffb378"),
      0x66:("M20 7A13 13 0 1 0 33 20M20 7V14M20 20L20 12M20 20L27 23M20 7H27","#bcb5e0"),
      0x67:("M8 9H32V31H8ZM12 15H19M23 15H28M12 20H24M12 25H17M21 25H28","#b3cee0"),
      0x68:("M6 15V11H18L22 15H34V29H6ZM14 22H26M20 17V27","#a8c8e8"),
      0x50:("M8 9H32V27H18L11 33V27H8ZM13 16H27M13 21H23","#b8a5fa"),
      0x65:("M8 16L16 9H24L32 16 35 29Q32 33 28 29L23 24H17L12 29Q8 33 5 29ZM11 18H19M15 14V22M26 17H27M30 21H31","#8ccefa"),
      0x59:("M10 12H30V33H10ZM15 8H25V15H15ZM15 21H25M15 26H25","#b5cbd9"),
      0x5d:("M8 16H15L22 10V30L15 24H8ZM26 14Q34 20 26 26M29 10Q40 20 29 30","#84d9e5"),
    }.get(code,("M7 10H33V30H7ZM12 16H28M12 21H23M12 26H25","#a5bacb"))
    if 0x80<=code<=0x88:
        number=code-0x80+1
        body=f'<rect x="8" y="8" width="24" height="20" rx="4" fill="none" stroke="{accent}" stroke-width="1.6"/><path d="M14 33H26" stroke="{accent}" stroke-width="1.4" stroke-linecap="round"/><text x="20" y="23" text-anchor="middle" font-size="13" font-weight="bold" fill="{accent}">{number}</text>'
    else:body=f'<path d="{glyph}" stroke="{accent}" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/>'
    svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40"><rect x="1.5" y="1.5" width="37" height="37" rx="9" fill="{accent}" fill-opacity=".09" stroke="{accent}" stroke-opacity=".20"/>{body}</svg>'
    if code==5:svg=earth_svg()
    try:
        loader=GdkPixbuf.PixbufLoader.new_with_type("svg");loader.write(svg.encode("utf8"));loader.close()
        img=Gtk.Image.new_from_pixbuf(loader.get_pixbuf());img.set_size_request(40,40);return img
    except (GLib.Error,ValueError):return None

def launcher_icon(code):
    if code in (2,5):return native_launcher_glyph(code) # Archivos and Earth use Grafito artwork
    ids,fallback=APP_ICONS.get(code,((),""))
    theme=Gtk.IconTheme.get_default()
    if theme is None:return native_launcher_glyph(code)
    # Missing .desktop entries are normal, particularly on the minimal root.
    # Some PyGObject versions raise TypeError rather than returning None.
    try:
        gi.require_version("GioUnix","2.0")
        from gi.repository import GioUnix
        desktop_info=GioUnix.DesktopAppInfo
    except (ImportError,ValueError,AttributeError):
        desktop_info=Gio.DesktopAppInfo
    for appid in ids:
        try:
            info=desktop_info.new(appid)
            icon=info.get_icon() if info else None
            if icon and theme.lookup_by_gicon(icon,24,Gtk.IconLookupFlags.FORCE_SIZE):
                img=Gtk.Image.new_from_gicon(icon,Gtk.IconSize.DIALOG);img.set_pixel_size(36);return img
        except (TypeError,GLib.Error,AttributeError):
            # An optional icon must never close the application launcher.
            continue
    return native_launcher_glyph(code)

def steam_unavailable():
    """Report missing local prerequisites. No startup probes or new processes."""
    if os.environ.get("GRAFITO_XWAYLAND_BUILT")=="0":
        return "Esta versión de Grafito se compiló sin XWayland."
    for program,name in (("/usr/bin/Xwayland","XWayland"),("/usr/local/bin/steam","el lanzador de ULTRA"),("/usr/bin/steam","el cliente de Steam")):
        if not Path(program).is_file() or not os.access(program,os.X_OK):
            return "Para abrir Steam falta "+name+"."
    return ""

def launcher(overview=False,games=False):
    title="Escritorios" if overview else "Juegos" if games else "Aplicaciones"
    win,box=real_window("Grafito / "+title)
    win.set_default_size(980 if not games else 860,690 if not (overview or games) else 550 if overview else 580)
    steam_reason=steam_unavailable() if not overview else ""
    game_hint=steam_reason or "Super + F10 abre el monitor de juegos. Super + F11 inicia el diagnóstico."
    status=Gtk.Label(label="Lanzadores y herramientas de la sesión local.")
    status.set_xalign(0);status.set_line_wrap(True);status.get_style_context().add_class("grafito-muted")
    hero=Gtk.Box(spacing=12);hero.get_style_context().add_class("grafito-menu-head")
    words=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=3)
    name=Gtk.Label(label=title);name.set_xalign(0);name.get_style_context().add_class("grafito-menu-title")
    words.pack_start(name,False,False,0);words.pack_start(status,False,False,0)
    hero.pack_start(words,True,True,0);box.pack_start(hero,False,False,0)
    def request(_,code):
        if code==0x41:
            reason=steam_unavailable()
            if reason:
                status.set_text(reason)
                return
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as s:
                s.sendto(bytes([code]),str(Path(os.environ["XDG_RUNTIME_DIR"])/"grafito-actions"))
            win.destroy()
        except (OSError,KeyError) as exc:status.set_text("No disponible: "+str(exc))
    if overview:
        status.set_text("Selecciona uno de los nueve espacios de trabajo. Super + número.")
        sections=[("Espacios",[(f"Espacio {i+1}  ·  Super+{i+1}",0x80+i) for i in range(9)])]
    elif games:
        sections=[
            ("Biblioteca",[("Steam  ·  XWayland",0x41),("Heronite  ·  GOG",0x51),("Juegos en vivo  ·  Super + F10",0x5b)]),
            ("Antes de jugar",[("Equipo  ·  Super + F9",6),("Almacenamiento  ·  Super + F7",0x55),("Sonido  ·  Super + A",0x5d)]),
            ("Rendimiento",[("Iniciar diagnóstico  ·  Super + F11",0x62),("Marcar incidencia  ·  Super + Shift + F11",0x63),("Informe gráfico  ·  Super + Shift + G",0x5c)])]
        status.set_text(game_hint)
    else:
        sections=[
          ("Anclados", [("Terminal  ·  Super+Enter",3),("Archivos  ·  Super+E",2),
            ("Brave  ·  Super+B",5),("Editor  ·  Super+N",1),("Discord",0x50),
            ("Juegos",0x65),("Steam (X11)",0x41),("Heronite",0x51),("Emoji  ·  Super+.",0x40),("Ajustes  ·  Super+I",4)]),
          ("Herramientas", [("Equipo",6),("Tareas  ·  Super+Esc",0x67),
            ("Ayuda  ·  Super+H",8),("Buscar archivos",0x52),("Archivos clásico",0x53),
            ("Carpetas BMO-X",0x54),("Almacenamiento",0x55),("USB",0x56),
            ("Personal",0x57),("Brave GPU",0x58),("Portapapeles",0x59),("Energía",0x5a),
            ("Diagnóstico gráfico",0x5c),("Sonido",0x5d),("Historial",0x66),("Archivos Windows",0x68)])
        ]
    search=Gtk.SearchEntry();search.set_placeholder_text("Buscar en Juegos" if games else "Buscar aplicaciones")
    search.set_size_request(270,-1)
    if not overview:hero.pack_end(search,False,False,0)
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
    listbox=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=15)
    listed=[];search_items=[]
    import unicodedata
    def normalized(value):
        return "".join(c for c in unicodedata.normalize("NFKD",value.casefold()) if not unicodedata.combining(c))
    for heading,items in sections:
        pinned=heading in ("Anclados","Espacios","Biblioteca")
        search_items.extend(items)
        section=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=7)
        section.get_style_context().add_class("grafito-section")
        section.get_style_context().add_class("grafito-menu-section")
        heading_label=Gtk.Label(label=heading);heading_label.set_xalign(0);heading_label.get_style_context().add_class("grafito-kicker")
        section.pack_start(heading_label,False,False,0)
        grid=Gtk.FlowBox();grid.set_selection_mode(Gtk.SelectionMode.NONE)
        grid.set_homogeneous(True);grid.set_min_children_per_line(2);grid.set_max_children_per_line(5 if heading=="Anclados" else 3)
        grid.set_row_spacing(8);grid.set_column_spacing(8)
        by_button={}
        for label,code in items:
            bt=Gtk.Button();bt.set_size_request(118 if pinned else 190,82 if pinned else 56);bt.get_style_context().add_class("grafito-tile")
            if pinned:bt.get_style_context().add_class("grafito-pinned")
            vertical=Gtk.Orientation.VERTICAL if pinned else Gtk.Orientation.HORIZONTAL
            content=Gtk.Box(orientation=vertical,spacing=5 if pinned else 8)
            icon=launcher_icon(code)
            if icon:
                if pinned:icon.set_halign(Gtk.Align.CENTER)
                content.pack_start(icon,False,False,0)
            name,_,shortcut=label.partition("  ·  ")
            words=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=2)
            text=Gtk.Label(label=name);text.set_xalign(.5 if pinned else 0);text.set_line_wrap(True)
            words.pack_start(text,False,False,0)
            if shortcut:
                hint=Gtk.Label(label=shortcut);hint.set_xalign(.5 if pinned else 0);hint.get_style_context().add_class("grafito-muted");words.pack_start(hint,False,False,0)
            content.pack_start(words,True,True,0);bt.add(content);bt.set_tooltip_text(label)
            if code==0x41 and steam_reason:
                bt.set_tooltip_text(steam_reason)
                hint=Gtk.Label(label="No disponible");hint.get_style_context().add_class("grafito-muted")
                words.pack_start(hint,False,False,0)
            bt.connect("clicked",request,code);grid.add(bt)
            by_button[bt]=normalized(label)
        grid.set_filter_func(lambda row, *_, labels=by_button: all(t in labels.get(row.get_child(),"") for t in normalized(search.get_text().strip()).split()))
        section.pack_start(grid,False,False,0);listbox.pack_start(section,False,False,0)
        listed.append((grid,section,by_button))
    def filter_apps(_):
        terms=normalized(search.get_text().strip()).split()
        count=0
        for grid,section,labels in listed:
            matches=sum(all(t in label for t in terms) for label in labels.values())
            section.set_visible(matches>0)
            grid.invalidate_filter();count+=matches
        status.set_text(f"{count} coincidencia(s)" if terms else (game_hint if games else "Lanzadores y herramientas de la sesión local."))
    search.connect("search-changed",filter_apps)
    def submit_search(_):
        terms=normalized(search.get_text().strip()).split()
        if not terms:return
        matches=[code for label,code in search_items if all(t in normalized(label) for t in terms)]
        if len(matches)==1:request(None,matches[0])
    search.connect("activate",submit_search)
    def escape(_,event):
        if event.keyval==Gdk.KEY_Escape:win.destroy();return True
        return False
    win.connect("key-press-event",escape)
    scroll.add(listbox);box.pack_start(scroll,True,True,0)
    win.show_all()
    if not overview:search.grab_focus()
    Gtk.main()
if len(sys.argv)>1:
    if sys.argv[1]=="settings": settings();sys.exit(0)
    if sys.argv[1]=="control": control_center();sys.exit(0)
    if sys.argv[1]=="launcher":launcher();sys.exit(0)
    if sys.argv[1]=="overview":launcher(True);sys.exit(0)
    if sys.argv[1]=="games":launcher(games=True);sys.exit(0)
    if sys.argv[1]=="terminal": terminal();sys.exit(0)
    if sys.argv[1]=="monitor": monitor();sys.exit(0)
    if sys.argv[1]=="emoji": emoji_picker();sys.exit(0)
    if sys.argv[1]=="browser-unavailable":
        win,box=real_window("Grafito / Navegador");box.pack_start(Gtk.Label(label="No hay formatos DMA-BUF importables en esta GPU."),True,True,0);win.show_all();Gtk.main();sys.exit(0)

win=Gtk.Window(title="GRAFITO • Editor Wayland")
win.set_default_size(760,450)
win.get_style_context().add_class("grafito-native");apply_native_style(win)
win.set_decorated(False)
box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12);box.set_border_width(20);win.add(box)
title=Gtk.Label(label="GRAFITO   /   EDITOR NATIVO WAYLAND");title.set_xalign(0);title.get_style_context().add_class("grafito-titlebar");box.pack_start(title,False,False,0)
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
