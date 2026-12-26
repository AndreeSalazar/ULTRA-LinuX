#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real Pango/Cairo glyph rasterization in the isolated ULTRA guest."""
import ctypes as C, gi
gi.require_version("Gtk","3.0")
from gi.repository import Gtk
# The deployed ULTRA image has native Cairo/Pango but not python-cairo.
# Invoke the stable C ABI without adding another installed package.
def bind(lib,name,restype,*argtypes):
    f=getattr(lib,name);f.restype=restype;f.argtypes=argtypes;return f
P=C.c_void_p;I=C.c_int;D=C.c_double;S=C.c_char_p
cairo=C.CDLL("libcairo.so.2");pango=C.CDLL("libpango-1.0.so.0")
pc=C.CDLL("libpangocairo-1.0.so.0");gobj=C.CDLL("libgobject-2.0.so.0")
image=bind(cairo,"cairo_image_surface_create",P,I,I,I)
create=bind(cairo,"cairo_create",P,P)
rgb=bind(cairo,"cairo_set_source_rgb",None,P,D,D,D)
fill=bind(cairo,"cairo_paint",None,P);move=bind(cairo,"cairo_move_to",None,P,D,D)
new_layout=bind(pc,"pango_cairo_create_layout",P,P)
font=bind(pango,"pango_font_description_from_string",P,S)
set_font=bind(pango,"pango_layout_set_font_description",None,P,P)
set_text=bind(pango,"pango_layout_set_text",None,P,S,I)
unknown=bind(pango,"pango_layout_get_unknown_glyphs_count",I,P)
show=bind(pc,"pango_cairo_show_layout",None,P,P)
flush=bind(cairo,"cairo_surface_flush",None,P)
pixels=bind(cairo,"cairo_image_surface_get_data",P,P)
stride=bind(cairo,"cairo_image_surface_get_stride",I,P)
size=bind(pango,"pango_layout_get_pixel_size",None,P,C.POINTER(I),C.POINTER(I))
free_font=bind(pango,"pango_font_description_free",None,P)
unref=bind(gobj,"g_object_unref",None,P)
destroy=bind(cairo,"cairo_destroy",None,P)
surface_destroy=bind(cairo,"cairo_surface_destroy",None,P)
cases=[("grin","\U0001f600"),("heart-vs16","\u2764\ufe0f"),
       ("zwj","\U0001f469\u200d\U0001f4bb"),("flag","\U0001f1f5\U0001f1ea"),
       ("skin","\U0001f44d\U0001f3fd")]
def paint(value,face,expect_color):
    surface=image(0,360,96);cr=create(surface)
    layout=new_layout(cr);desc=font(face.encode())
    try:
        rgb(cr,0,0,0);fill(cr);rgb(cr,1,1,1);move(cr,10,10)
        set_font(layout,desc);set_text(layout,value.encode(),-1)
        assert unknown(layout)==0, (value,unknown(layout))
        show(cr,layout);flush(surface)
        data=C.string_at(pixels(surface),stride(surface)*96)
        colors=0;lit=0
        for i in range(0,len(data),4):
            b,g,r,a=data[i:i+4]
            lit+=int(max(r,g,b)>40)
            colors+=int(max(r,g,b)-min(r,g,b)>35 and max(r,g,b)>65)
        assert lit>25 and (not expect_color or colors>25),(value,lit,colors)
        w=I();h=I();size(layout,C.byref(w),C.byref(h));width=w.value
    finally:
        free_font(desc);unref(layout);destroy(cr);surface_destroy(surface)
    assert width>0
    return width,colors
widths=[]
for name,ch in cases:
    w,c=paint(ch,"Noto Color Emoji 32",True);widths.append(w)
    print(f"GRAFITO_EMOJI_RASTER {name} width={w} color_pixels={c}",flush=True)
# Sequence should not render independent pictograms spanning multiple ems.
assert all(0.5*widths[0]<w<1.6*widths[0] for w in widths)
paint("Espa\u00f1ol: ping\u00fcino, acci\u00f3n","Sans 18",False)
paint("Grafito \U0001f600","Sans 24",True)
theme=Gtk.IconTheme.new();theme.set_custom_theme("Adwaita")
loaded=0
for name in ("utilities-terminal","system-file-manager","web-browser","accessories-text-editor","preferences-system","utilities-system-monitor","help-browser","face-smile"):
    if theme.has_icon(name):
        image=theme.load_icon(name,24,Gtk.IconLookupFlags.FORCE_SIZE)
        assert image.get_width()>0;loaded+=1
assert loaded>=4,loaded
print(f"GRAFITO_EMOJI_FONT_PASS cases={len(cases)} spanish=true fallback=true icons={loaded}",flush=True)
