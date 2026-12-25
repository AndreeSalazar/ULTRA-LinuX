#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Bounded real Xlib client for the isolated Grafito XWayland test."""
import ctypes as c
import pathlib
import time

x = c.CDLL("libX11.so.6")
def bind(name, result, *args):
    f = getattr(x, name)
    f.restype, f.argtypes = result, args
    return f
P, U, I = c.c_void_p, c.c_ulong, c.c_int
open_display = bind("XOpenDisplay", P, c.c_char_p)
root = bind("XDefaultRootWindow", U, P)
create = bind("XCreateSimpleWindow", U, P, U, I, I, c.c_uint, c.c_uint, c.c_uint, U, U)
title = bind("XStoreName", I, P, U, c.c_char_p)
select = bind("XSelectInput", I, P, U, c.c_long)
map_window = bind("XMapWindow", I, P, U)
unmap = bind("XUnmapWindow", I, P, U)
clear = bind("XClearWindow", I, P, U)
flush = bind("XFlush", I, P)
pending = bind("XPending", I, P)
next_event = bind("XNextEvent", I, P, P)
destroy = bind("XDestroyWindow", I, P, U)
close = bind("XCloseDisplay", I, P)
display = open_display(None)
if not display:
    raise RuntimeError("XOpenDisplay failed")
window = create(display, root(display), 0, 0, 200, 160, 0, 0, 0x40d080)
if not window:
    close(display)
    raise RuntimeError("XCreateSimpleWindow failed")
try:
    title(display, window, b"Grafito X11 real")
    select(display, window, (1 << 15) | (1 << 17))
    map_window(display, window)
    flush(display)
    event = (c.c_long * 24)()
    painted = False
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        while pending(display):
            next_event(display, c.byref(event))
            kind = c.cast(c.byref(event), c.POINTER(I))[0]
            if kind in (12, 19, 22): # Expose, MapNotify, ConfigureNotify
                clear(display, window)
                flush(display)
                if kind == 12 and not painted:
                    pathlib.Path("x11.ok").write_text("X11_EXPOSE_OK\n")
                    print("X11_EXPOSE_OK", flush=True)
                    painted = True
        if pathlib.Path("x11.close").is_file():
            if not painted:
                raise RuntimeError("close requested before paint")
            unmap(display, window)
            flush(display)
            print("X11_CLIENT_UNMAP", flush=True)
            time.sleep(.3)
            break
        time.sleep(.02)
    else:
        raise RuntimeError("X11 test timed out")
finally:
    destroy(display, window)
    close(display)
