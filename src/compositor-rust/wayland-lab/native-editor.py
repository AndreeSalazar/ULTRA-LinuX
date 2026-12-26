#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""An actual GTK3 Wayland editor, bounded by the native Grafito test session."""
import json
import os, sys, gi, subprocess, socket
from gi.repository import GLib
if len(sys.argv)>1 and sys.argv[1] in ("settings","emoji","monitor","launcher","overview","games","terminal","browser-unavailable"):
    GLib.set_prgname("grafito-"+sys.argv[1])
else:
    GLib.set_prgname("grafito-editor")
from pathlib import Path
import tempfile
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk, Gio, Pango, GdkPixbuf
if os.environ.get("WAYLAND_DISPLAY")!="grafito-live" or os.environ.get("GDK_BACKEND")!="wayland":
    raise SystemExit("Grafito isolated session only")
css=Gtk.CssProvider()
css.load_from_data(b"window {background:#10151d;color:#e9eef5;} textview text {background:#181f28;color:#e9eef5; font-size: 16px; font-family: \"JetBrains Mono\", \"Noto Color Emoji\", monospace;} label {color:#e9eef5;} button {background-image:none;background:#252d37;border:1px solid #38424f;border-radius:7px;color:#e9eef5;box-shadow:none;text-shadow:none;} button:hover {background:#30414c;border-color:#527e88;} button.grafito-window-close {background:#38242c;color:#ffbdc2;} button.grafito-window-close:hover {background:#58323b;border-color:#a35f6a;}")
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
    for label,tip,cb in [("−","Minimizar",lambda _:win.iconify()),("[ ]","Maximizar / restaurar",lambda _:toggle_full(win)),("×","Cerrar",lambda _:win.destroy())]:
        button=Gtk.Button(label=label);button.set_tooltip_text(tip);button.set_size_request(36,32);button.connect("clicked",cb);header.pack_start(button,False,False,0)
        if tip=="Cerrar":button.get_style_context().add_class("grafito-window-close")
    box.pack_start(header,False,False,0)
    win.connect("destroy",Gtk.main_quit)
    return win,box

def settings():
    import re, threading, queue
    win,outer=real_window("Grafito / Configuración")
    win.set_default_size(1020,720)
    win.get_style_context().add_class("grafito-settings")
    outer.get_children()[0].get_style_context().add_class("gs-titlebar")
    theme=Gtk.CssProvider()
    theme.load_from_data(b"""
    window.grafito-settings {background:#0b1018;color:#eef3fa;font-family:sans-serif;font-size:15px;}
    .grafito-settings viewport,.grafito-settings scrolledwindow {background:#0b1018;}
    .grafito-settings label {color:#e9eef6;}
    .grafito-settings .gs-titlebar {padding:8px 12px;background:#111925;border:1px solid #253346;border-radius:12px;}
    .grafito-settings .gs-titlebar label {font-weight:700;font-size:14px;}
    .grafito-settings .gs-heading {font-size:32px;font-weight:700;}
    .grafito-settings .gs-kicker {color:#68d4dc;font-size:11px;font-weight:700;}
    .grafito-settings .gs-muted {color:#a4b1c0;font-size:13px;}
    .grafito-settings .gs-card {background:#151d29;border:1px solid #2a3a4d;border-radius:18px;padding:20px;}
    .grafito-settings .gs-section {font-weight:700;font-size:17px;}
    .grafito-settings button {background-image:none;background:#232c37;color:#edf5fa;border:1px solid #384758;border-radius:8px;padding:7px 12px;box-shadow:none;text-shadow:none;}
    .grafito-settings button:hover {background:#314555;border-color:#6599a7;}
    .grafito-settings button.gs-selected,.grafito-settings button.gs-primary {background:#243d45;border-color:#52858b;color:#f5ffff;}
    .grafito-settings button.grafito-window-close {background:#38242c;color:#ffbdc2;border-color:#5b3943;}
    .grafito-settings button.grafito-window-close:hover {background:#58323b;}
    .grafito-settings button.gs-selected label,.grafito-settings button.gs-primary label {color:#f5ffff;font-weight:700;}
    .grafito-settings button:disabled {opacity:.42;}
    .grafito-settings .gs-nav {background:#101824;border:1px solid #25344a;border-radius:16px;padding:14px;}
    .grafito-settings .gs-nav button {background:transparent;border-color:transparent;padding:13px 12px;}
    .grafito-settings .gs-chip {color:#91d9e0;font-size:12px;font-weight:700;background:#152d36;border:1px solid #284b57;border-radius:10px;padding:8px;}
    .grafito-settings .gs-mini-value {font-size:16px;font-weight:700;color:#b5f4fb;}
    .grafito-settings .gs-critical {background:#332631;border-color:#754256;color:#ffddbd;}
    .grafito-settings .gs-critical:hover {background:#503344;border-color:#bb7d8a;}
    .grafito-settings .gs-row {background:#11202e;border:1px solid #294054;border-radius:10px;padding:10px;}
    .grafito-settings .gs-nav button label {font-weight:600;}
    .grafito-settings .gs-nav button.gs-selected {background:#20343d;border-color:#427983;}
    .grafito-settings .gs-nav button label {color:#c8d4e3;}
    .grafito-settings .gs-nav button.gs-selected label {color:#c7fbff;}
    .grafito-settings scale trough {background:#0f141b;border:1px solid #394657;min-height:6px;border-radius:5px;}
    .grafito-settings scale highlight {background:#5bd2d9;border:0;border-radius:5px;}
    .grafito-settings scale slider {background:#e0f9ff;border:1px solid #7adbe2;box-shadow:none;}
    .grafito-settings .gs-warning {color:#ffd398;font-size:13px;}
    .grafito-settings .gs-value {font-size:26px;font-weight:700;color:#b5f4fb;}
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
        b=styled(col(12),"gs-card");add(page,b);add(b,text(title,"gs-section"))
        if subtitle:add(b,text(subtitle,"gs-muted"))
        return b
    def grid_buttons(box,items,callback,columns=3):
        g=Gtk.Grid(column_spacing=8,row_spacing=8,column_homogeneous=True)
        found={}
        for i,(label,key) in enumerate(items):
            b=button(label,lambda _,k=key:callback(k));g.attach(b,i%columns,i//columns,1,1);found[key]=b
        add(box,g);return found
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.AUTOMATIC,Gtk.PolicyType.AUTOMATIC)
    outer.pack_start(scroll,True,True,0)
    shell=Gtk.Box(spacing=24);shell.set_halign(Gtk.Align.FILL);shell.set_valign(Gtk.Align.START)
    shell.set_border_width(20);scroll.add(shell)
    nav=styled(col(10),"gs-nav");nav.set_size_request(205,-1);nav.set_valign(Gtk.Align.START);shell.pack_start(nav,False,False,0)
    add(nav,text("ULTRA  /  GRAFITO","gs-kicker"));add(nav,text("Centro de control","gs-section"));add(nav,text("Tu escritorio. Tus ajustes.","gs-muted"))
    stack=Gtk.Stack();stack.set_transition_type(Gtk.StackTransitionType.NONE);stack.set_hhomogeneous(False);stack.set_vhomogeneous(False)
    stack.set_size_request(560,-1);stack.set_hexpand(True);shell.pack_start(stack,True,True,0)
    tabs={}
    def select(name):
        stack.set_visible_child_name(name)
        for k,b in tabs.items():mark(b,k==name)
    pages={}
    for name,title,sub in [
        ("display","Pantalla","Resolucion, frecuencia y presentación"),
        ("look","Apariencia","Personaliza el material y el acento"),
        ("audio","Sonido","Mezclador profesional y salida real PipeWire"),
        ("notifications","Notificaciones","Prueba y consulta los avisos de las aplicaciones"),
        ("pointer","Ratón","Sensibilidad del puntero y precisión física"),
        ("help","Atajos","Acciones de escritorio y ventanas")]:
        page=col(16);add(page,text(title,"gs-heading"));add(page,text(sub,"gs-muted"))
        stack.add_named(page,name);pages[name]=page
        tabs[name]=add(nav,button(title,lambda _,k=name:select(k)));tabs[name].get_child().set_xalign(0)
    add(nav,text("VULKAN  /  DRM-KMS","gs-chip"))
    def responsive(_,allocation):
        # Vertically stack navigation when a tiled window is narrow.
        narrow=allocation.width<850
        orientation=Gtk.Orientation.VERTICAL if narrow else Gtk.Orientation.HORIZONTAL
        if shell.get_orientation()!=orientation:shell.set_orientation(orientation)
        width=375 if narrow else 560
        if stack.get_size_request()[0]!=width:stack.set_size_request(width,-1)
    scroll.connect("size-allocate",responsive)
    config=Path.home()/".config"
    notice=card(pages["notifications"],"Avisos del escritorio","Comprueba que una notificación real alcance el escritorio.")
    notice_result=add(notice,text("Todavía no se ha enviado una prueba.","gs-muted"))
    def test_notice(_):
        try:
            subprocess.Popen(["/usr/bin/notify-send","-a","Grafito","Grafito","Las notificaciones del escritorio funcionan."],stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            notice_result.set_text("Prueba enviada. Debe aparecer un aviso en pantalla; si no aparece, revisa el informe de sesión.")
        except OSError as exc:notice_result.set_text("No se pudo iniciar notify-send: "+str(exc))
    add(notice,button("Enviar notificación de prueba",test_notice,"gs-primary"))
    add(notice,text("No se concede permiso a aplicaciones ni se desactivan avisos del sistema desde esta prueba.","gs-muted"))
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
    actual=os.environ.get("GRAFITO_ACTUAL_MODE","No disponible")
    modes=[x for x in dict.fromkeys(os.environ.get("GRAFITO_AVAILABLE_MODES","").split(",")) if re.fullmatch(r"\d+x\d+@\d+(?:\.\d+)?",x)]
    saved=read_small(config/"grafito-display-mode").strip()
    selected=[saved if saved in modes else actual if actual in modes else modes[0] if modes else ""]
    display=pages["display"]
    physical=card(display,"Señal activa","Modo físico del conector. Las aplicaciones usan la resolución física.")
    add(physical,text(actual+" Hz","gs-value"))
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
    x11=card(display,"Juegos XWayland","Automático intenta DRI3/Present con DMA-BUF y vuelve a software si el arranque no es compatible. Experimental; no garantiza FPS.")
    xcfg=config/"grafito-xwayland-mode"
    xmode=read_small(xcfg,32).strip()
    if xmode not in ("auto","software"):xmode="auto"
    xstatus=add(x11,text("Preferencia: "+("Automático" if xmode=="auto" else "Software de rescate"),"gs-muted"))
    xbuttons={}
    def xwayland_mode(key):
        try:
            atomic(xcfg,key+"\n",".grafito-xwayland-")
            for k,b in xbuttons.items():mark(b,k==key)
            xstatus.set_text("Guardado. Sal con Super+Shift+M y vuelve a Grafito para aplicar.")
        except OSError as exc:xstatus.set_text("No se pudo guardar: "+str(exc))
    xbuttons.update(grid_buttons(x11,[("Automático (GPU)","auto"),("Software (rescate)","software")],xwayland_mode,2))
    for k,b in xbuttons.items():mark(b,k==xmode)
    cfg=config/"grafito-appearance";appearance={"glass":"1","accent":"0"}
    for line in read_small(cfg).splitlines():
        k,_,v=line.partition("=")
        if k=="glass" and v in ("0","1"):appearance[k]=v
        if k=="accent" and v in tuple(map(str,range(5))):appearance[k]=v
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
    look_buttons["accent"]=grid_buttons(accent,[(name,str(i)) for i,name in enumerate(["Cian","Azul","Violeta","Ámbar","Coral"])],lambda v:save_appearance("accent",v))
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
    output=card(pages["audio"],"Salida predeterminada","Nivel real del sistema")
    selector=Gtk.ComboBoxText();add(output,selector);selector.set_sensitive(False)
    audio=add(output,text("Consultando…","gs-value"))
    scale=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,0,100,1);scale.set_draw_value(False);scale.set_hexpand(True)
    add(output,scale);scale.set_sensitive(False)
    state={"closed":False,"updating":False,"busy":False,"timer":0,"available":False,"actual":0.0}
    boost=Gtk.CheckButton(label="Amplificación profesional (hasta 500 %)");add(output,boost)
    boost.set_sensitive(False)
    add(output,text("MODO NORMAL · 0–100 %", "gs-chip"))
    add(output,text("Más de 100 % puede distorsionar o producir un volumen peligroso. Actívalo solo si lo necesitas.","gs-warning"))
    mute=add(output,button("Silenciar / restaurar"));mute.set_halign(Gtk.Align.START);mute.set_sensitive(False)
    info=add(output,text("Los ajustes se aplican a la salida de audio real.","gs-muted"))
    mixer=card(pages["audio"],"Mezclador de aplicaciones", "Controla un flujo o una salida real; los elementos se actualizan mientras están activos.")
    mix_selector=Gtk.ComboBoxText();add(mixer,mix_selector);mix_selector.set_sensitive(False)
    mix_value=add(mixer,text("Selecciona una aplicación", "gs-mini-value"))
    mix_scale=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,0,100,1);mix_scale.set_draw_value(False);mix_scale.set_hexpand(True);mix_scale.set_sensitive(False);add(mixer,mix_scale)
    mix_mute=add(mixer,button("Silenciar / restaurar flujo"));mix_mute.set_sensitive(False);mix_mute.set_halign(Gtk.Align.START)
    mix_info=add(mixer,text("Los flujos aparecen cuando reproducen audio.","gs-muted"))
    state.update(mix_target=None,mix_entries={},mix_actual=0.0,mix_timer=0,mix_available=False)
    effects=card(pages["audio"],"Efectos PipeWire","Ecualizador real y espacio estereo; no HRTF simulado")
    effect_status=add(effects,text("Consultando filtro.","gs-muted"))
    profiles=Gtk.ComboBoxText();add(effects,profiles)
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
            state["available"]=False
            scale.set_sensitive(False);mute.set_sensitive(False);boost.set_sensitive(False);selector.set_sensitive(False);profiles.set_sensitive(False)
            effect_toggle.set_sensitive(False);apply_eq.set_sensitive(False)
            mix_selector.set_sensitive(False);mix_scale.set_sensitive(False);mix_mute.set_sensitive(False);state["mix_available"]=False
            for control,_,_ in controls.values():control.set_sensitive(False)
            return False
        state["updating"]=True
        selected=data["seleccionado"]
        selector.remove_all()
        for sink in data["salidas"]:
            channels=" / ".join(sink["channels"])
            selector.append(sink["name"],sink["description"]+(" ("+channels+")" if channels else ""))
        if selected:selector.set_active_id(selected)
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
        if stack.get_visible_child_name()=="audio" and not state["busy"] and not state["timer"] and not state["mix_timer"]:request()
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
        ("Ventanas",[("Super + Q","Cerrar aplicación"),("Alt + Tab","Cambiar ventana"),("Super + Numpad","Acomodar por posición"),("Super + número","Cambiar espacio")]),
        ("Escritorio",[("Super + Enter","Terminal"),("Super + E","Archivos"),("Super + B","Brave"),("Super + I","Configuración"),("Super + S / Impr Pant","Captura de pantalla"),("Super + .","Emoji y símbolos"),("Super + Shift + M","Volver al menú")])]:
        c=card(pages["help"],title)
        for key,desc in keys:
            row=Gtk.Box(spacing=12);k=text(key,"gs-kicker");k.set_size_request(171,-1);row.pack_start(k,False,False,0);row.pack_start(text(desc),True,True,0);add(c,row)
    add(pages["help"],text("Al maximizar, acerca el puntero al borde para mostrar panel y dock.","gs-muted"))
    select("display");win.show_all();Gtk.main()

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
    label.set_line_wrap(True);box.pack_start(label,False,False,0)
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
            b=Gtk.Button();b.set_tooltip_text(name);b.set_size_request(86,64)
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
def launcher_icon(code):
    ids,fallback=APP_ICONS.get(code,((),""))
    theme=Gtk.IconTheme.get_default()
    if theme is None:return None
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
                return Gtk.Image.new_from_gicon(icon,Gtk.IconSize.LARGE_TOOLBAR)
        except (TypeError,GLib.Error,AttributeError):
            # An optional icon must never close the application launcher.
            continue
    if fallback and theme.has_icon(fallback):
        return Gtk.Image.new_from_icon_name(fallback,Gtk.IconSize.LARGE_TOOLBAR)
    return None

def launcher(overview=False,games=False):
    title="Escritorios" if overview else "Juegos" if games else "Aplicaciones"
    win,box=real_window("Grafito / "+title)
    win.set_default_size(810,575 if not overview else 420)
    status=Gtk.Label(label="Elige una ventana o espacio. Se ejecuta en tu sesión Grafito.")
    status.set_xalign(0);box.pack_start(status,False,False,0)
    def request(_,code):
        try:
            with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as s:
                s.sendto(bytes([code]),str(Path(os.environ["XDG_RUNTIME_DIR"])/"grafito-actions"))
            win.destroy()
        except (OSError,KeyError) as exc:status.set_text("No disponible: "+str(exc))
    if overview:
        sections=[("Espacios",[(f"Espacio {i+1}",0x80+i) for i in range(9)])]
    elif games:
        sections=[("Biblioteca",[
          ("Steam (X11)",0x41),("Heronite",0x51),("Juegos en vivo",0x5b),
          ("Almacenamiento",0x55),("Diagnóstico gráfico",0x5c)])]
        status.set_text("Abre tus lanzadores habituales. Steam requiere compatibilidad XWayland.")
    else:
        sections=[
          ("Aplicaciones", [("Terminal  ·  Super+Enter",3),("Archivos  ·  Super+E",2),
            ("Brave  ·  Super+B",5),("Editor  ·  Super+N",1),("Discord",0x50),
            ("Juegos",0x65),("Steam (X11)",0x41),("Heronite",0x51),("Emoji  ·  Super+.",0x40)]),
          ("Herramientas", [("Ajustes  ·  Super+I",4),("Equipo",6),("Tareas  ·  Super+Esc",0x67),
            ("Ayuda  ·  Super+H",8),("Buscar archivos",0x52),("Archivos clásico",0x53),
            ("Carpetas BMO-X",0x54),("Almacenamiento",0x55),("USB",0x56),
            ("Personal",0x57),("Brave GPU",0x58),("Portapapeles",0x59),("Energía",0x5a),
            ("Diagnóstico gráfico",0x5c),("Sonido",0x5d),("Historial",0x66),("Archivos Windows",0x68)])
        ]
    search=Gtk.SearchEntry();search.set_placeholder_text("Buscar aplicaciones")
    if not overview:box.pack_start(search,False,False,0)
    scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
    listbox=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=15)
    listed=[]
    for heading,items in sections:
        section=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=7)
        heading_label=Gtk.Label(label=heading);heading_label.set_xalign(0)
        section.pack_start(heading_label,False,False,0)
        grid=Gtk.FlowBox();grid.set_selection_mode(Gtk.SelectionMode.NONE)
        grid.set_homogeneous(True);grid.set_min_children_per_line(2);grid.set_max_children_per_line(3)
        grid.set_row_spacing(8);grid.set_column_spacing(8)
        by_button={}
        for label,code in items:
            bt=Gtk.Button();bt.set_size_request(205,54)
            content=Gtk.Box(spacing=8)
            icon=launcher_icon(code)
            if icon:content.pack_start(icon,False,False,0)
            text=Gtk.Label(label=label);text.set_xalign(0);text.set_line_wrap(True)
            content.pack_start(text,True,True,0);bt.add(content);bt.set_tooltip_text(label)
            bt.connect("clicked",request,code);grid.add(bt)
            by_button[bt]=label.casefold()
        grid.set_filter_func(lambda row, *_, labels=by_button: search.get_text().casefold().strip() in labels.get(row.get_child(),""))
        section.pack_start(grid,False,False,0);listbox.pack_start(section,False,False,0)
        listed.append(grid)
    search.connect("search-changed",lambda *_:[g.invalidate_filter() for g in listed])
    scroll.add(listbox);box.pack_start(scroll,True,True,0)
    win.show_all();Gtk.main()
if len(sys.argv)>1:
    if sys.argv[1]=="settings": settings();sys.exit(0)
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
