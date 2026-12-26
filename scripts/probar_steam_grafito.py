#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real Bash/AF_UNIX fixtures for Steam handoff, no Steam account or host X server."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading

if not hasattr(socket, 'AF_UNIX') or os.name != 'posix':
    raise SystemExit('Use a Linux VM with AF_UNIX datagram support')
source_path = Path(sys.argv[1]) if len(sys.argv)==2 else Path(__file__).resolve().parents[1]/'src/rootfs/bin/steam'
original = source_path.read_text()
assert '/usr/bin/steam "$@"' in original and 'time.monotonic() + 10' in original
with tempfile.TemporaryDirectory(prefix='ultra-steam-grafito-') as tmp:
    base=Path(tmp)
    runtime=base/'runtime'; runtime.mkdir(mode=0o700)
    home=base/'home'; home.mkdir(mode=0o700)
    tools=base/'bin'; tools.mkdir()
    def executable(name,content):
        path=tools/name;path.write_text(content);path.chmod(0o755);return path
    executable('id','#!/bin/sh\necho 1000\n')
    executable('findmnt','#!/bin/sh\necho /juegos ext4 rw\n')
    executable('notify-send','#!/bin/sh\nexit 0\n')
    hud=executable('ultra-hud','#!/usr/bin/python\nimport json,os,sys\nfrom pathlib import Path\nPath(os.environ["RECORD"]).write_text(json.dumps({"argv":sys.argv[1:],"DISPLAY":os.environ.get("DISPLAY"),"XAUTHORITY":os.environ.get("XAUTHORITY"),"GDK_BACKEND":os.environ.get("GDK_BACKEND"),"WAYLAND_DISPLAY":os.environ.get("WAYLAND_DISPLAY")}))\n')
    record=base/'result.json'
    actions=runtime/'grafito-actions'
    xdisplay=base/'X90'
    authdir=runtime/'grafito-xauth'
    marker=authdir/'ready';auth=authdir/'Xauthority'
    # Replace only fixture storage/command paths; preserve the real request,
    # ownership checks, wait loop and argument forwarding.
    wrapper=base/'steam'
    fixture=original.replace('/juegos/usuarios/ultra',str(home)).replace('/tmp/.X11-unix/X90',str(xdisplay)).replace('/usr/local/bin/ultra-hud',str(hud)).replace('/run/ultra-bibliotecas.json',str(base/'absent.json'))
    wrapper.write_text(fixture);wrapper.chmod(0o755)
    env=dict(os.environ,HOME=str(home),PATH=str(tools)+':/usr/local/bin:/usr/bin',RECORD=str(record),XDG_RUNTIME_DIR=str(runtime),XDG_CURRENT_DESKTOP='Grafito',GDK_BACKEND='wayland',WAYLAND_DISPLAY='grafito-live',DISPLAY=':77',XAUTHORITY='foreign')
    args=['steam://run/230410','-applaunch','230410','two words','$(touch never-execute)']
    authdir.mkdir(mode=0o700)
    auth.write_bytes(b'x'*46);auth.chmod(0o600)
    with socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM) as ctrl,socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as x11:
        ctrl.bind(str(actions));ctrl.settimeout(2)
        x11.bind(str(xdisplay));x11.listen(1)
        seen=[]
        def request():
            seen.append(ctrl.recv(8))
            marker.write_text(':90\n');marker.chmod(0o600)
        dispatch=threading.Thread(target=request)
        dispatch.start()
        subprocess.run([str(wrapper),*args],env=env,check=True,cwd=base,timeout=12)
        dispatch.join()
        assert seen==[b'\x42'],seen
        result=json.loads(record.read_text())
        assert result=={'argv':['ejecutar','/usr/bin/steam',*args],'DISPLAY':':90','XAUTHORITY':str(auth),'GDK_BACKEND':None,'WAYLAND_DISPLAY':'grafito-live'},result
        assert not (base/'never-execute').exists()
        # Existing desktop sessions keep their original display and auth.
        record.unlink()
        alt=dict(env,XDG_CURRENT_DESKTOP='Hyprland')
        subprocess.run([str(wrapper),*args],env=alt,check=True,cwd=base,timeout=2)
        result=json.loads(record.read_text())
        assert result['DISPLAY']==':77' and result['XAUTHORITY']=='foreign'
        assert result['argv'][2:]==args
        # Wrong marker cannot launch; shorten only the fixture timeout.
        marker.write_text(':91\n');marker.chmod(0o600);record.unlink()
        wrapper.write_text(fixture.replace('time.monotonic() + 10','time.monotonic() + 0.2'))
        assert subprocess.run([str(wrapper),*args],env=env,cwd=base,timeout=2).returncode!=0
        assert ctrl.recv(8)==b'\x42' and not record.exists()
        # Symlinked authorization is rejected even with correct display.
        marker.write_text(':90\n')
        auth.unlink();outside=base/'foreign-auth';outside.write_bytes(b'x'*46);outside.chmod(0o600);auth.symlink_to(outside)
        assert subprocess.run([str(wrapper),*args],env=env,cwd=base,timeout=2).returncode!=0
        assert ctrl.recv(8)==b'\x42' and not record.exists()
print('GRAFITO_STEAM_WRAPPER_PASS demand=private auth=validated args=preserved hyprland=unchanged reject_wrong_marker=true reject_symlink=true no_real_steam=true')
