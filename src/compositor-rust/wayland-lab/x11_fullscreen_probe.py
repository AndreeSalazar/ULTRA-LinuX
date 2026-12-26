#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Two real Xlib clients emulate a Steam window and fullscreen game, no games/account."""
import ctypes as c
from pathlib import Path
import time

x = c.CDLL("libX11.so.6")
P,U,I,L = c.c_void_p,c.c_ulong,c.c_int,c.c_long
def bind(name,result,*args):
    f=getattr(x,name);f.restype=result;f.argtypes=args;return f
open_display=bind("XOpenDisplay",P,c.c_char_p)
root=bind("XDefaultRootWindow",U,P)
create=bind("XCreateSimpleWindow",U,P,U,I,I,c.c_uint,c.c_uint,c.c_uint,U,U)
title=bind("XStoreName",I,P,U,c.c_char_p)
map_window=bind("XMapWindow",I,P,U)
unmap=bind("XUnmapWindow",I,P,U)
raise_window=bind("XRaiseWindow",I,P,U)
clear=bind("XClearWindow",I,P,U)
select=bind("XSelectInput",I,P,U,L)
flush=bind("XFlush",I,P)
pending=bind("XPending",I,P)
next_event=bind("XNextEvent",I,P,P)
destroy=bind("XDestroyWindow",I,P,U)
close=bind("XCloseDisplay",I,P)
intern=bind("XInternAtom",U,P,c.c_char_p,I)
focus=bind("XGetInputFocus",I,P,c.POINTER(U),c.POINTER(I))
get_geom=bind("XGetGeometry",I,P,U,c.POINTER(U),c.POINTER(I),c.POINTER(I),c.POINTER(c.c_uint),c.POINTER(c.c_uint),c.POINTER(c.c_uint),c.POINTER(c.c_uint))
get_property=bind("XGetWindowProperty",I,P,U,U,L,L,I,U,c.POINTER(U),c.POINTER(I),c.POINTER(U),c.POINTER(U),c.POINTER(P))
free=bind("XFree",I,P)
class Message(c.Structure):
    _fields_=[("type",I),("serial",U),("send_event",I),("display",P),("window",U),("message_type",U),("format",I),("data",L*5)]
send=bind("XSendEvent",I,P,U,I,L,c.POINTER(Message))
d=open_display(None)
assert d,"XOpenDisplay failed"
r=root(d)
state=intern(d,b"_NET_WM_STATE",0)
full=intern(d,b"_NET_WM_STATE_FULLSCREEN",0)
activated=intern(d,b"_NET_WM_STATE_FOCUSED",0)
def atoms(w):
    typ,n,remaining,fmt,buf=U(),U(),U(),I(),P()
    status=get_property(d,w,state,0,32,0,4,c.byref(typ),c.byref(fmt),c.byref(n),c.byref(remaining),c.byref(buf))
    assert status==0
    try:
        return set(c.cast(buf,c.POINTER(U))[:n.value]) if buf and fmt.value==32 else set()
    finally:
        if buf:free(buf)
def geometry(w):
    rr=U();xx=I();yy=I();ww=c.c_uint();hh=c.c_uint();border=c.c_uint();depth=c.c_uint()
    assert get_geom(d,w,c.byref(rr),c.byref(xx),c.byref(yy),c.byref(ww),c.byref(hh),c.byref(border),c.byref(depth))
    return ww.value,hh.value
def focused():
    w=U();revert=I();focus(d,c.byref(w),c.byref(revert));return w.value
def set_fullscreen(w,enabled):
    msg=Message(33,0,1,d,w,state,32,(L*5)(int(enabled),full,0,1,0))
    assert send(d,r,0,(1<<19)|(1<<20),c.byref(msg))
    flush(d)
def pump():
    ev=(L*24)()
    while pending(d):
        next_event(d,c.byref(ev))
        kind=c.cast(c.byref(ev),c.POINTER(I))[0]
        # Event window field for these events is not needed; repaint both alive clients.
        if kind in (12,19,22):
            for w in windows:clear(d,w)
            flush(d)
def wait(label,predicate,seconds=6):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        pump()
        if predicate():return
        time.sleep(.02)
    raise RuntimeError(label)
def signal(name):
    Path(name).write_text("ok\n")
def gate(name):
    wait(name,Path(name).is_file,8)
steam=create(d,r,0,0,400,300,0,0,0x40d080)
game=create(d,r,10,10,360,260,0,0,0x3040e0)
windows=[steam,game]
try:
    for w,name in [(steam,b"Steam fixture"),(game,b"Game fixture")]:
        title(d,w,name)
        select(d,w,(1<<15)|(1<<17))
    map_window(d,steam);flush(d)
    wait("Steam initial focus",lambda:focused()==steam)
    map_window(d,game);flush(d)
    wait("New game not focused",lambda:focused()==game and activated in atoms(game))
    set_fullscreen(game,True)
    wait("Game fullscreen denied",lambda:full in atoms(game) and geometry(game)==(1280,720) and focused()==game)
    # Background Steam cannot obscure the fullscreen game via XRaiseWindow.
    raise_window(d,steam);flush(d)
    time.sleep(.15)
    pump()
    assert focused()==game and full in atoms(game) and geometry(game)==(1280,720)
    signal("fullscreen-on.ok")
    gate("fullscreen-off")
    set_fullscreen(game,False)
    wait("Fullscreen state did not clear",lambda:full not in atoms(game) and geometry(game)!=(1280,720))
    signal("fullscreen-off.ok")
    gate("workspace-away")
    set_fullscreen(game,True)
    # Request from an inactive workspace cannot switch it or activate the game.
    time.sleep(.4)
    pump()
    assert full not in atoms(game) and activated not in atoms(game)
    signal("inactive.ok")
    gate("workspace-back")
    wait("Game focus not restored on workspace return",lambda:focused()==game and activated in atoms(game))
    unmap(d,game);flush(d);windows.remove(game)
    try:
        wait("Steam focus not restored",lambda:focused()==steam and activated in atoms(steam))
    except RuntimeError as e:
        raise RuntimeError(f"{e}: actual_focus={focused()} steam={steam} atoms={sorted(atoms(steam))} activated={activated}") from e
    signal("restored.ok")
    gate("fullscreen-probe-close")
    print("GRAFITO_X11_FULLSCREEN_CLIENT_PASS focus=true full=true remove=true isolated_workspace=true restore=true",flush=True)
finally:
    for w in (game,steam):destroy(d,w)
    close(d)
