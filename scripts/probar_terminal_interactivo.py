#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Real Linux PTY: even inherited no-echo mode becomes visible and is restored."""
import errno, os, pty, select, subprocess, sys, termios, time
exe=sys.argv[1]
master,slave=pty.openpty()
initial=termios.tcgetattr(slave);initial[3]&=~termios.ECHO
termios.tcsetattr(slave,termios.TCSANOW,initial)
p=subprocess.Popen([exe,'--ayuda-ui'],stdin=slave,stdout=slave,stderr=slave,start_new_session=True)
data=bytearray()
def until(needle,seconds=5):
    start=len(data);end=time.monotonic()+seconds
    while needle not in data[start:]:
        if time.monotonic()>end:raise AssertionError((needle,bytes(data[-2000:])))
        if select.select([master],[],[],.1)[0]:
            try:data.extend(os.read(master,65536))
            except OSError as e:
                if e.errno==errno.EIO:raise RuntimeError('TTY closed') from e
                raise
    return bytes(data[start:])
try:
    until(b'[Q]')
    assert termios.tcgetattr(slave)[3]&termios.ECHO
    os.write(master,b'/pantalla')
    until(b'/pantalla')  # MUST be visible before Enter.
    os.write(master,b'\n')
    until(b'Buscar / pantalla')
    # Wait for the prompt before exiting; the restored copied mode is checked.
    os.write(master,b'q\n')
    assert p.wait(timeout=5)==0
    assert termios.tcgetattr(slave)==initial
    print('ULTRA_TERMINAL_HELP_ECHO_RESTORE_PASS')
finally:
    if p.poll() is None:p.kill();p.wait()
    os.close(master);os.close(slave)
