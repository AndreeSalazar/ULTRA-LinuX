#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Minimal real Wayland wl_shm/xdg-shell client for the isolated Grafito test."""
import array
import mmap
import os
import select
import socket
import struct
import sys
import time

def u(*values):
    return struct.pack("=" + "I" * len(values), *values)

def string(s):
    b = s.encode() + b"\0"
    return u(len(b)) + b + b"\0" * (-len(b) % 4)

def read_string(b, offset):
    n, = struct.unpack_from("=I", b, offset)
    return b[offset+4:offset+4+n-1].decode(), offset+4+(n+3)//4*4

def receive(sock, n):
    data = bytearray()
    while len(data) < n:
        chunk = sock.recv(n-len(data))
        if not chunk:
            raise EOFError("Wayland closed")
        data.extend(chunk)
    return bytes(data)

def event(sock):
    obj, header = struct.unpack("=II", receive(sock, 8))
    n, op = header >> 16, header & 0xffff
    assert 8 <= n <= 65536 and n % 4 == 0
    return obj, op, receive(sock, n-8)

def req(sock, obj, op, args=b"", fd=None):
    data = u(obj, ((8+len(args)) << 16) | op) + args
    if fd is None:
        sock.sendall(data)
    else:
        n = sock.sendmsg([data], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", [fd]))])
        sock.sendall(data[n:])

def frame_lease_probe(sock, out, initial_color, check_release, mailbox=False, supersede=False):
    """Two real commits while the first transaction awaits confirmation."""
    w,h=200,160
    size=w*h*4
    fd=os.memfd_create("grafito-frame-lease",os.MFD_CLOEXEC)
    seen=set()
    deleted=set()
    def consume():
        obj,op,b=event(sock)
        if obj==1 and op==0:raise RuntimeError("Wayland protocol error: "+repr(b))
        if obj==1 and op==1:deleted.add(struct.unpack("=I",b)[0])
        if obj==6 and op==0:req(sock,6,3,b)
        if obj==8 and op==0:req(sock,8,4,b)
        if supersede and (obj,op)==(14,0):assert (12,0) in seen,"new callback before old callback"
        if (obj,op) in [(11,0),(12,0),(14,0),(15,0),(16,0),(17,0),(18,0)]:
            if (obj,op) in seen:raise AssertionError("callback/release duplicated")
            seen.add((obj,op))
        return obj,op
    def wait_until(predicate, forbidden=()):
        deadline=time.monotonic()+8
        while not predicate():
            assert time.monotonic()<deadline,"frame lease phase timeout"
            if select.select([sock],[],[],0.01)[0]:consume()
            assert not seen.intersection(forbidden),("premature event",seen)
    def marker(name):
        with open(name,"x") as f:f.write("OK\n")
    forbidden=[(12,0),(14,0)]+([(11,0)] if check_release else [])
    try:
        os.ftruncate(fd,size*2)
        with mmap.mmap(fd,size*2) as m:
            m[:size]=u(0xff000000|initial_color)*(w*h)
            m[size:]=u(0xff0033ee)*(w*h)
        req(sock,5,0,u(10,size*2),fd=fd)
        req(sock,10,0,u(11,0,w,h,w*4,1))
        req(sock,7,1,u(11,0,0));req(sock,7,9,u(0,0,w,h));req(sock,7,3,u(12));req(sock,7,6)
        marker("lease-first")
        wait_until(lambda:os.path.exists("lease-replace"),forbidden)
        req(sock,10,0,u(13,size,w,h,w*4,1))
        req(sock,7,1,u(13,0,0));req(sock,7,9,u(0,0,w,h));req(sock,7,3,u(14));req(sock,7,6)
        req(sock,1,0,u(15))
        wait_until(lambda:(15,0) in seen,forbidden)
        marker("lease-committed")
        if supersede:
            wait_until(lambda:(12,0) in seen and (14,0) in seen and (11,0) in seen)
            marker(out)
            req(sock,11,0);req(sock,13,0);req(sock,10,1)
            return
        wait_until(lambda:(12,0) in seen and (not check_release or (11,0) in seen),[(14,0)])
        marker("lease-first-done")
        if mailbox:
            wait_until(lambda:os.path.exists("lease-third"),[(14,0)])
            req(sock,7,3,u(16));req(sock,7,6);req(sock,1,0,u(17))
            wait_until(lambda:(17,0) in seen,[(14,0),(16,0)])
            marker("lease-third-committed")
            wait_until(lambda:(14,0) in seen and (16,0) in seen)
            marker(out)
            req(sock,11,0);req(sock,13,0);req(sock,10,1)
            return
        wait_until(lambda:(14,0) in seen)
        marker("lease-second-done")
        wait_until(lambda:os.path.exists("lease-third"))
        req(sock,7,3,u(16));req(sock,7,6);req(sock,1,0,u(17))
        wait_until(lambda:(17,0) in seen,[(16,0)])
        marker("lease-third-committed")
        wait_until(lambda:os.path.exists("lease-destroy"),[(16,0)])
        req(sock,9,0);req(sock,8,0);req(sock,7,0);req(sock,1,0,u(18))
        wait_until(lambda:(18,0) in seen,[(16,0)])
        marker("lease-destroyed")
        wait_until(lambda:16 in deleted,[(16,0)])
        marker(out)
        req(sock,11,0);req(sock,13,0);req(sock,10,1)
    finally:os.close(fd)


def main():
    color = int(sys.argv[1], 16)
    out = sys.argv[2]
    decorate=len(sys.argv)>3 and sys.argv[3]=="decorate"
    lease_mode=len(sys.argv)>3 and sys.argv[3] in ("lease","callback-only","mailbox","supersede")
    manager_id,deco_id=10,11
    pool_id,buffer_id,frame_id=(12,13,14) if decorate else (10,11,12)
    socket_path = os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ.get("WAYLAND_DISPLAY","grafito-lab"))
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(8)
        sock.connect(socket_path)
        req(sock, 1, 1, u(2))  # display.get_registry
        req(sock, 1, 0, u(3))  # display.sync
        globals_ = {}
        while True:
            obj, op, b = event(sock)
            if obj == 1 and op == 0:
                raise RuntimeError("Wayland protocol error: " + repr(b))
            if obj == 3 and op == 0:
                break
            if obj == 2 and op == 0:
                name, = struct.unpack_from("=I", b)
                iface, p = read_string(b, 4)
                ver, = struct.unpack_from("=I", b, p)
                globals_[iface] = (name, ver)
        for iface, version, id_ in [("wl_compositor",4,4),("wl_shm",1,5),("xdg_wm_base",1,6)]:
            name, ver = globals_[iface]
            req(sock,2,0,u(name)+string(iface)+u(min(ver,version),id_))
        req(sock,4,0,u(7))  # wl_surface
        req(sock,6,2,u(8,7)) # xdg_surface
        req(sock,8,1,u(9)) # xdg_toplevel
        req(sock,9,2,string("Grafito real wl_shm probe"))
        if decorate:
            name,ver=globals_["zxdg_decoration_manager_v1"]
            req(sock,2,0,u(name)+string("zxdg_decoration_manager_v1")+u(1,manager_id))
            req(sock,manager_id,1,u(deco_id,9))
            req(sock,deco_id,1,u(2))
        req(sock,7,6)
        decorated=False
        while True:
            obj, op, b = event(sock)
            if obj == 1 and op == 0:
                raise RuntimeError("Wayland protocol error: " + repr(b))
            if obj == 6 and op == 0:
                req(sock,6,3,b)
            if decorate and obj==deco_id and op==0:
                decorated=struct.unpack("=I",b)[0]==2
            if obj == 8 and op == 0:
                req(sock,8,4,b)
                break
        if decorate:
            assert decorated,"expected server-side decoration configure"
        if lease_mode:
            frame_lease_probe(sock,out,color,sys.argv[3] in ("lease","mailbox","supersede"),sys.argv[3]=="mailbox",sys.argv[3]=="supersede")
            return
        w,h=200,160
        fd=os.memfd_create("grafito-probe",os.MFD_CLOEXEC)
        try:
            os.ftruncate(fd,w*h*4)
            with mmap.mmap(fd,w*h*4) as m:
                m[:]=u(0xff000000|color)*(w*h)
            req(sock,5,0,u(pool_id,w*h*4),fd=fd) # fd occupies no wire bytes
            req(sock,pool_id,0,u(buffer_id,0,w,h,w*4,1)) # XRGB8888
            req(sock,7,1,u(buffer_id,0,0))
            req(sock,7,9,u(0,0,w,h)) # damage_buffer
            req(sock,7,3,u(frame_id))
            req(sock,7,6)
            while True:
                obj,op,b=event(sock)
                if obj == 1 and op == 0:
                    raise RuntimeError("Wayland protocol error: "+repr(b))
                if obj == 6 and op == 0:
                    req(sock,6,3,b)
                if obj == frame_id and op == 0:
                    break
            with open(out,"x") as f:
                f.write("FRAME_CALLBACK_OK\n")
            if len(sys.argv)>3 and sys.argv[3]=="integrated":
                deadline=time.monotonic()+15
                while not os.path.exists("integrated-stop"):
                    assert time.monotonic()<deadline,"integrated lab did not stop"
                    time.sleep(0.02)
                return
            if decorate:
                # Honor compositor close, acknowledge configure messages while
                # exercising maximize/minimize and restoration.
                while True:
                    obj,op,b=event(sock)
                    if obj==1 and op==0: raise RuntimeError("Wayland protocol error: "+repr(b))
                    if obj==6 and op==0:req(sock,6,3,b)
                    if obj==8 and op==0:req(sock,8,4,b)
                    if obj==9 and op==1:
                        with open("closed.ok","x") as f:f.write("SERVER_CLOSE_OK\n")
                        break
            else:time.sleep(3)
        finally:
            os.close(fd)
        if decorate:req(sock,deco_id,0);req(sock,manager_id,0)
        req(sock,9,0);req(sock,8,0);req(sock,7,0);req(sock,buffer_id,0);req(sock,pool_id,1)
if __name__=="__main__":
    main()
