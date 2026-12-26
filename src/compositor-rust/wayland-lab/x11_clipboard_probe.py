#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Private real Xlib clipboard owner/requestor; synthetic text only."""
import ctypes as c
from pathlib import Path
import time

x=c.CDLL("libX11.so.6")
P,U,I=c.c_void_p,c.c_ulong,c.c_int
B=c.c_ubyte

def bind(name,res,*args):
    f=getattr(x,name);f.restype=res;f.argtypes=args;return f

open_display=bind("XOpenDisplay",P,c.c_char_p)
root=bind("XDefaultRootWindow",U,P)
create=bind("XCreateSimpleWindow",U,P,U,I,I,c.c_uint,c.c_uint,c.c_uint,U,U)
title=bind("XStoreName",I,P,U,c.c_char_p)
map_window=bind("XMapWindow",I,P,U)
select_input=bind("XSelectInput",I,P,U,c.c_long)
flush=bind("XFlush",I,P)
pending=bind("XPending",I,P)
next_event=bind("XNextEvent",I,P,P)
destroy=bind("XDestroyWindow",I,P,U)
close=bind("XCloseDisplay",I,P)
atom=bind("XInternAtom",U,P,c.c_char_p,I)
convert=bind("XConvertSelection",I,P,U,U,U,U,U)
set_owner=bind("XSetSelectionOwner",I,P,U,U,U)
get_owner=bind("XGetSelectionOwner",U,P,U)
change=bind("XChangeProperty",I,P,U,U,U,I,I,P,I)
get=bind("XGetWindowProperty",I,P,U,U,c.c_long,c.c_long,I,U,c.POINTER(U),c.POINTER(I),c.POINTER(U),c.POINTER(U),c.POINTER(P))
free=bind("XFree",I,P)
send=bind("XSendEvent",I,P,U,I,c.c_long,P)

class PropertyNotify(c.Structure):
    _fields_=[('type',I),('serial',U),('send_event',I),('display',P),('window',U),('atom',U),('time',U),('state',I)]
class SelectionRequest(c.Structure):
    _fields_=[('type',I),('serial',U),('send_event',I),('display',P),('owner',U),('requestor',U),('selection',U),('target',U),('property',U),('time',U)]
class SelectionNotify(c.Structure):
    _fields_=[('type',I),('serial',U),('send_event',I),('display',P),('requestor',U),('selection',U),('target',U),('property',U),('time',U)]

NATIVE='Grafito Wayland caf\u00e9 \U0001f642\n'.encode()
XTEXT='Grafito X11 pi\u00f1a \U0001f31f\n'.encode()
d=open_display(None);assert d,'private XOpenDisplay failed'
w=create(d,root(d),0,0,200,160,0,0,0x40d080);assert w
try:
    title(d,w,b'Grafito clipboard X11 probe');select_input(d,w,1<<22);map_window(d,w);flush(d)
    clipboard,utf8,targets,prop,clock=[atom(d,n,0) for n in [b'CLIPBOARD',b'UTF8_STRING',b'TARGETS',b'GRAFITO_TEST_SELECTION',b'GRAFITO_TEST_TIMESTAMP']]
    Path('xclip-started.ok').write_text('X_CONNECTED')
    phase=0;requested=None;requested_time=None;completed_times=set();done=False
    deadline=time.monotonic()+25
    while not done and time.monotonic()<deadline:
        while pending(d):
            ev=(c.c_long*24)();next_event(d,c.byref(ev));kind=c.cast(c.byref(ev),c.POINTER(I))[0]
            if kind==28: # PropertyNotify gives a real X server timestamp
                n=PropertyNotify.from_buffer(ev)
                if requested is not None and requested_time is None and n.atom==clock and n.state==0:
                    requested_time=n.time
                    assert requested_time not in completed_times
                    convert(d,clipboard,utf8,prop,w,requested_time);flush(d)
            elif kind==31: # SelectionNotify
                n=SelectionNotify.from_buffer(ev)
                # Smithay 0.7 may emit a duplicate failure for a completed
                # transfer when the same requestor asks again. ICCCM replies
                # carry request timestamps: reject anything other than our
                # outstanding transaction, except known completed duplicates.
                if n.time in completed_times:
                    assert n.property==0,'unexpected duplicate successful transfer'
                    print('XCLIP_COMPLETED_REQUEST_DUPLICATE_REJECTED',flush=True)
                    continue
                assert requested is not None and requested_time==n.time and n.requestor==w and n.target==utf8
                if requested=='deny':assert n.property==0,'background X request unexpectedly granted'
                else:
                    assert n.property==prop,'foreground selection request denied'
                    at=U();fmt=I();count=U();after=U();data=P()
                    assert get(d,w,prop,0,1024,1,utf8,c.byref(at),c.byref(fmt),c.byref(count),c.byref(after),c.byref(data))==0
                    try:
                        assert at.value==utf8 and fmt.value==8 and after.value==0
                        assert c.string_at(data,count.value)==NATIVE,'native payload mismatch'
                    finally:
                        if data:free(data)
                Path('xclip-'+requested+'.ok').write_text('EXACT' if requested!='deny' else 'DENIED')
                completed_times.add(requested_time);requested=None;requested_time=None
            elif kind==30: # SelectionRequest for owned X11 text
                r=SelectionRequest.from_buffer(ev);p=r.property or r.target;result=0
                if r.selection==clipboard and r.target==targets:
                    types=(U*2)(targets,utf8)
                    change(d,r.requestor,p,4,32,0,c.cast(types,P),2);result=p # XA_ATOM
                elif r.selection==clipboard and r.target==utf8:
                    data=(B*len(XTEXT)).from_buffer_copy(XTEXT)
                    change(d,r.requestor,p,utf8,8,0,c.cast(data,P),len(XTEXT));result=p
                answer=(c.c_long*24)();n=SelectionNotify.from_buffer(answer)
                n.type=31;n.display=d;n.requestor=r.requestor;n.selection=r.selection;n.target=r.target;n.property=result;n.time=r.time
                send(d,r.requestor,0,0,c.byref(answer));flush(d)
        commands=['read','deny','read2','own','exit']
        if requested is None and phase<len(commands) and Path('xclip-'+commands[phase]).exists():
            command=commands[phase];phase+=1
            if command=='exit':done=True
            elif command=='own':
                set_owner(d,clipboard,w,0);flush(d);assert get_owner(d,clipboard)==w
                Path('xclip-own.ok').write_text('OWNED')
            else:
                requested=command
                # A property write round-trip yields a unique valid server
                # timestamp instead of using CurrentTime for all requests.
                stamp=B(phase);change(d,w,clock,utf8,8,0,c.byref(stamp),1);flush(d)
        time.sleep(.005)
    assert done,'X11 clipboard probe timeout'
finally:
    destroy(d,w);close(d)
