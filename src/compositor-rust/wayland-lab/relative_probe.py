#!/usr/bin/python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real Wayland wire client: constraint + relative motion, no input emulation."""
from pathlib import Path
import mmap, os, socket, struct, sys
from probe import u,string,read_string,event,req

mode=sys.argv[1]
assert mode in ("lock","confine")
with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as sock:
    sock.settimeout(10)
    sock.connect(str(Path(os.environ["XDG_RUNTIME_DIR"])/os.environ["WAYLAND_DISPLAY"]))
    req(sock,1,1,u(2));req(sock,1,0,u(3))
    globals_={}
    while True:
        obj,op,b=event(sock)
        if (obj,op)==(1,0):raise RuntimeError(repr(b))
        if (obj,op)==(3,0):break
        if (obj,op)==(2,0):
            name,=struct.unpack_from("=I",b);iface,p=read_string(b,4)
            globals_[iface]=(name,struct.unpack_from("=I",b,p)[0])
    def bind(iface,ver,id_):
        name,maxver=globals_[iface];req(sock,2,0,u(name)+string(iface)+u(min(ver,maxver),id_))
    bind("wl_compositor",4,4);bind("wl_shm",1,5);bind("xdg_wm_base",1,6)
    req(sock,4,0,u(7));req(sock,6,2,u(8,7));req(sock,8,1,u(9))
    # Allocate client object IDs consecutively; Wayland cannot skip unallocated IDs.
    bind("wl_seat",5,10)
    bind("zwp_relative_pointer_manager_v1",1,11);bind("zwp_pointer_constraints_v1",1,12)
    pointer_id,relative_id,pool_id,buffer_id,constraint_id=13,14,15,16,17
    req(sock,10,0,u(pointer_id)) # wl_pointer
    req(sock,11,1,u(relative_id,pointer_id)) # relative pointer
    req(sock,9,2,string("Grafito pointer constraint probe"));req(sock,7,6)
    def read():
        obj,op,b=event(sock)
        if (obj,op)==(1,0):raise RuntimeError("Wayland protocol error "+repr(b))
        if (obj,op)==(6,0):req(sock,6,3,b)
        if (obj,op)==(8,0):req(sock,8,4,b)
        return obj,op,b
    while read()[:2]!=(8,0):pass
    w,h=200,160
    fd=os.memfd_create("grafito-pointer-probe",os.MFD_CLOEXEC)
    try:
        os.ftruncate(fd,w*h*4)
        with mmap.mmap(fd,w*h*4) as m:m[:]=u(0xff234567)*(w*h)
        req(sock,5,0,u(pool_id,w*h*4),fd=fd)
        req(sock,pool_id,0,u(buffer_id,0,w,h,w*4,1))
        req(sock,7,1,u(buffer_id,0,0));req(sock,7,9,u(0,0,w,h));req(sock,7,6)
        while read()[:2]!=(pointer_id,0):pass # pointer focus only after actual server routing
        req(sock,12,1 if mode=="lock" else 2,u(constraint_id,7,pointer_id,0,2)) # persistent capture
        while read()[:2]!=(constraint_id,0):pass
        Path("capture.ok").write_text(mode)
        while True:
            obj,op,b=read()
            if (obj,op)==(pointer_id,2):raise AssertionError("absolute motion escaped capture")
            if (obj,op)==(relative_id,0):
                hi,lo,dx,dy,ux,uy=struct.unpack("=IIiiii",b)
                assert hi or lo
                assert (dx,dy,ux,uy)==(6144*256,-2688,4096*256,-1792),(dx,dy,ux,uy)
                break
        Path("relative.ok").write_text("RAW_AND_ACCELERATED_DELTA_OK")
        # The test compositor switches workspace; a persistent lock/confine
        # must deactivate even though the client did not request release.
        while read()[:2]!=(constraint_id,1):pass
        req(sock,constraint_id,0)
        # Destroy is asynchronous. Confirm server dispatch before the test
        # re-enters the workspace, otherwise persistent capture can reactivate.
        sync_id=18
        req(sock,1,0,u(sync_id))
        while read()[:2]!=(sync_id,0):pass
        Path("released.ok").write_text("FOCUS_RELEASE_OK_DESTROY_SYNCED")
        while read()[:2]!=(pointer_id,2):pass
        Path("absolute.ok").write_text("ORDINARY_POINTER_MOTION_OK")
    finally:os.close(fd)
