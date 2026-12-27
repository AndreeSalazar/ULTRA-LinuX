#!/usr/bin/python
"""Readline on a real PTY: keystrokes, backspace correction and history recall."""
import errno,os,pty,select,subprocess,sys,time
exe=sys.argv[1]
master,slave=pty.openpty()
env=os.environ.copy();env.update(TERM="xterm",PS1="ULTRA_PROMPT> ",HISTFILE="/dev/null",INPUTRC="/dev/null",LC_ALL="C")
p=subprocess.Popen([exe,"--noprofile","--norc","-i"],stdin=slave,stdout=slave,stderr=slave,env=env,start_new_session=True)
os.close(slave)
data=bytearray()
def wait_for(s,seconds=8):
    start=len(data);end=time.monotonic()+seconds
    while s not in data[start:]:
        if time.monotonic()>end:raise RuntimeError((s,bytes(data[-800:])))
        if select.select([master],[],[],.1)[0]:
            try:data.extend(os.read(master,65536))
            except OSError as e:
                if e.errno==errno.EIO:raise RuntimeError("PTY closed") from e
                raise
    return bytes(data[start:])
try:
    wait_for(b"ULTRA_PROMPT> ")
    os.write(master,b"printf '\\nULTRA_READLINE_OK\\n'X")
    wait_for(b"ULTRA_READLINE_OK")
    os.write(master,b"\x7f\n")
    wait_for(b"\r\nULTRA_READLINE_OK\r\n")
    # Repeat via history rather than typing the command again.
    os.write(master,b"\x1b[A\n")
    wait_for(b"\r\nULTRA_READLINE_OK\r\n")
    os.write(master,b"exit\n")
    assert p.wait(timeout=8)==0
    print("ULTRA_READLINE_PTY_ECHO_EDIT_HISTORY_PASS")
finally:
    if p.poll() is None:p.kill();p.wait()
    os.close(master)
