#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Minimal real Wayland wl_shm/xdg-shell client for the isolated Grafito test."""
import array
import mmap
import os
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

def main():
    color = int(sys.argv[1], 16)
    out = sys.argv[2]
    decorate=len(sys.argv)>3 and sys.argv[3]=="decorate"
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
