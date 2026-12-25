#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Negative authentication tests against the isolated lab display only."""
import ctypes as c
import os
import pathlib
import secrets
import socket
import stat
import struct
import sys

runtime=pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
directory=runtime/"grafito-xauth"
auth=directory/"Xauthority"
def mode(p):
    m=p.lstat()
    assert m.st_uid==os.getuid()
    return stat.S_IMODE(m.st_mode)
assert mode(directory)==0o700 and mode(auth)==0o600
assert auth.is_file() and not auth.is_symlink()
display=sys.argv[1]
assert display==":90",display
x=c.CDLL("libX11.so.6")
x.XOpenDisplay.argtypes=[c.c_char_p]
x.XOpenDisplay.restype=c.c_void_p
x.XCloseDisplay.argtypes=[c.c_void_p]
def denied(authority,label):
    os.environ["XAUTHORITY"]=str(authority)
    d=x.XOpenDisplay(display.encode())
    if d:
        x.XCloseDisplay(d)
        raise RuntimeError(f"{label}: unauthorized X11 access accepted")
    print(label,flush=True)
denied(runtime/"absent.Xauthority","XAUTH_NO_COOKIE_DENIED")
wrong=runtime/"wrong.Xauthority"
def field(data):
    return struct.pack(">H",len(data))+data
record=struct.pack(">H",65535)+field(b"")+field(b"90")+field(b"MIT-MAGIC-COOKIE-1")+field(secrets.token_bytes(16))
fd=os.open(wrong,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
try:
    with os.fdopen(fd,"wb") as f:f.write(record)
    denied(wrong,"XAUTH_WRONG_COOKIE_DENIED")
finally:
    wrong.unlink()
port=6000+int(display[1:])
for path in (pathlib.Path("/proc/net/tcp"),pathlib.Path("/proc/net/tcp6")):
    if path.exists():
        for line in path.read_text().splitlines()[1:]:
            parts=line.split()
            assert not (parts[3]=="0A" and int(parts[1].split(":")[1],16)==port),"X11 TCP listener present"
print("XAUTH_PRIVATE_MODE_OK TCP_LISTENER_ABSENT",flush=True)
