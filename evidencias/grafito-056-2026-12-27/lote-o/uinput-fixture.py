#!/usr/bin/python3
# Isolated QEMU guest only. Creates one synthetic input node, no host devices.
import os,fcntl,struct,time,pathlib
assert "QEMU" in pathlib.Path("/sys/class/dmi/id/sys_vendor").read_text()
fd=os.open("/dev/uinput",os.O_WRONLY|os.O_NONBLOCK)
try:
 for ev in (1,2):fcntl.ioctl(fd,0x40045564,ev)
 for key in (30,272):fcntl.ioctl(fd,0x40045565,key)
 for rel in (0,1):fcntl.ioctl(fd,0x40045566,rel)
 setup=struct.pack("HHHH80sI",3,0x1234,0x5678,1,b"Grafito fixture virtual",0)
 assert len(setup)==92
 fcntl.ioctl(fd,0x405c5503,setup);fcntl.ioctl(fd,0x5501)
 deadline=time.monotonic()+8
 while True:
  for p in pathlib.Path("/sys/class/input").glob("event*"):
   if (p/"device/name").read_text().strip()=="Grafito fixture virtual":
    dev=pathlib.Path("/dev/input")/p.name
    if dev.exists():break
  else:
   if time.monotonic()>=deadline:raise RuntimeError("virtual evdev not created")
   time.sleep(.05);continue
  break
 os.chown(dev,1000,1000);os.chmod(dev,0o600)
 pathlib.Path("/run/grafito-test-evdev").write_text(str(dev))
 deadline=time.monotonic()+10
 while not pathlib.Path("/tmp/grafito-input-reader-ready").exists():
  assert time.monotonic()<deadline,"reader not ready";time.sleep(.01)
 records=[(2,0,3),(2,1,-2),(1,272,1),(0,0,0),(1,272,0),(1,30,1),(0,0,0),(1,30,0),(0,0,0)]
 raw=b"".join(struct.pack("@llHHi",0,0,k,c,v) for k,c,v in records)
 assert len(raw)==24*len(records)
 assert os.write(fd,raw)==len(raw)
 deadline=time.monotonic()+8
 while not pathlib.Path("/tmp/grafito-input-reader-done").exists():
  assert time.monotonic()<deadline,"reader did not complete";time.sleep(.01)
 print("GRAFITO_QEMU_UINPUT_WRITER_PASS")
finally:
 try:fcntl.ioctl(fd,0x5502)
 finally:os.close(fd)
