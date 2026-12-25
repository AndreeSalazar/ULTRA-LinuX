#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real Xlib event probe: receive input, refuse unsupported close, then accept ICCCM."""
import ctypes as c
import pathlib
import time
x=c.CDLL("libX11.so.6")
def bind(name,result,*args):
    f=getattr(x,name)
    f.restype,f.argtypes=result,args
    return f
P,U,I=c.c_void_p,c.c_ulong,c.c_int
open_display=bind("XOpenDisplay",P,c.c_char_p)
root=bind("XDefaultRootWindow",U,P)
create=bind("XCreateSimpleWindow",U,P,U,I,I,c.c_uint,c.c_uint,c.c_uint,U,U)
title=bind("XStoreName",I,P,U,c.c_char_p)
select=bind("XSelectInput",I,P,U,c.c_long)
map_window=bind("XMapWindow",I,P,U)
clear=bind("XClearWindow",I,P,U)
flush=bind("XFlush",I,P)
sync=bind("XSync",I,P,I)
pending=bind("XPending",I,P)
next_event=bind("XNextEvent",I,P,P)
destroy=bind("XDestroyWindow",I,P,U)
close=bind("XCloseDisplay",I,P)
intern=bind("XInternAtom",U,P,c.c_char_p,I)
protocols=bind("XSetWMProtocols",I,P,U,c.POINTER(U),I)
lookup=bind("XLookupKeysym",U,P,I)
class KeyButton(c.Structure):
    _fields_=[("type",I),("serial",U),("send_event",I),("display",P),("window",U),
        ("root",U),("subwindow",U),("time",U),("x",I),("y",I),("x_root",I),("y_root",I),
        ("state",c.c_uint),("code",c.c_uint),("same_screen",I)]
class ClientMessage(c.Structure):
    _fields_=[("type",I),("serial",U),("send_event",I),("display",P),("window",U),
        ("message_type",U),("format",I),("data",c.c_long*5)]
display=open_display(None)
if not display:raise RuntimeError("XOpenDisplay failed")
window=create(display,root(display),0,0,200,160,0,0,0x40d080)
assert window
delete_atom=intern(display,b"WM_DELETE_WINDOW",0)
protocol_atom=intern(display,b"WM_PROTOCOLS",0)
try:
    title(display,window,b"Grafito X11 input real")
    # No WM_DELETE_WINDOW initially. The compositor must NOT destroy us.
    select(display,window,(1<<0)|(1<<1)|(1<<2)|(1<<3)|(1<<4)|(1<<6)|(1<<15)|(1<<17)|(1<<21))
    map_window(display,window)
    flush(display)
    event=(c.c_long*24)()
    seen=set()
    armed=False
    marked=False
    deadline=time.monotonic()+15
    while time.monotonic()<deadline:
        while pending(display):
            next_event(display,c.byref(event))
            kind=c.cast(c.byref(event),c.POINTER(I))[0]
            if kind in (12,19,22):
                clear(display,window);flush(display)
                if kind==12:seen.add("expose")
            elif kind==9:
                seen.add("focus")
                print("X11_FOCUS_OK",flush=True)
            elif kind in (7,6):
                seen.add("pointer")
            elif kind in (4,5):
                e=c.cast(c.byref(event),c.POINTER(KeyButton))[0]
                if e.window==window and e.code==1:
                    seen.add("buttonpress" if kind==4 else "buttonrelease")
                    print("X11_BUTTON_OK",kind,e.code,flush=True)
            elif kind in (2,3):
                e=c.cast(c.byref(event),c.POINTER(KeyButton))[0]
                key=lookup(c.byref(event),0)
                if e.window==window and key==0x61:
                    seen.add("keypress" if kind==2 else "keyrelease")
                    print("X11_KEY_OK",kind,hex(key),flush=True)
            elif kind==33:
                msg=c.cast(c.byref(event),c.POINTER(ClientMessage))[0]
                if msg.window==window and msg.message_type==protocol_atom and msg.format==32 and msg.data[0]==delete_atom:
                    assert armed,"WM_DELETE before registration"
                    print("X11_WM_DELETE_OK",flush=True)
                    pathlib.Path("x11-delete.ok").write_text("WM_DELETE received normally\n")
                    break
            elif kind==17:
                raise RuntimeError("unexpected X11 destruction")
        if pathlib.Path("x11-delete.ok").is_file():break
        if {"expose","focus","pointer","buttonpress","buttonrelease","keypress","keyrelease"}<=seen and not marked:
            pathlib.Path("x11-input.ok").write_text("input complete\n")
            print("X11_INPUT_OK",sorted(seen),flush=True)
            marked=True
        if pathlib.Path("x11-arm").is_file() and not armed:
            assert marked
            atom=U(delete_atom)
            assert protocols(display,window,c.byref(atom),1)
            sync(display,0)
            armed=True
            pathlib.Path("x11-armed.ok").write_text("WM_DELETE registered\n")
            print("X11_ARMED_AFTER_REFUSAL",flush=True)
        time.sleep(.01)
    else:
        raise RuntimeError(f"X11 input timeout, seen={seen} armed={armed}")
finally:
    destroy(display,window)
    close(display)
