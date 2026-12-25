#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Terminate only the owned :90 XWayland test child of the isolated VM compositor."""
import os
import pathlib
import signal
import sys
assert os.environ.get("GRAFITO_XWAYLAND_LAB")=="1"
parent=int(sys.argv[1])
p=pathlib.Path("/proc")/str(parent)
assert (p/"comm").read_text().strip().startswith("grafito-wayland")
candidates=[]
for path in pathlib.Path("/proc").iterdir():
    if not path.name.isdecimal():continue
    try:
        if (path/"comm").read_text().strip()!="Xwayland":continue
        status=(path/"status").read_text()
        ppid=next(x.split()[1] for x in status.splitlines() if x.startswith("PPid:"))
        uid=next(x.split()[1] for x in status.splitlines() if x.startswith("Uid:"))
        args=(path/"cmdline").read_bytes().split(b"\0")
        if int(ppid)==parent and int(uid)==os.getuid() and b":90" in args and b"-rootless" in args:
            candidates.append(int(path.name))
    except (OSError,StopIteration):continue
assert len(candidates)==1,candidates
pid=candidates[0]
# A pidfd ensures no unrelated process can receive the failure-injection signal.
fd=os.pidfd_open(pid)
try:
    path=pathlib.Path("/proc")/str(pid)
    assert (path/"comm").read_text().strip()=="Xwayland"
    assert b":90" in (path/"cmdline").read_bytes().split(b"\0")
    signal.pidfd_send_signal(fd,signal.SIGKILL)
finally:
    os.close(fd)
print("XAUTH_OWNED_XSERVER_FAILURE_INJECTED",flush=True)
