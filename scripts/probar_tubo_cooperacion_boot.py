#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Boot a verified SSD candidate using synthetic GPT, no physical disks."""
import hashlib,pathlib,re,socket,subprocess,tarfile,time,shlex,sys,json,struct,uuid,zlib

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=(ROOT/'build').resolve()
out=(ROOT/sys.argv[1]).resolve()
assert out.is_relative_to(BUILD) and out.name.startswith('tubo-cooperacion-')
meta=json.loads((out/'imagen.json').read_text())
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
image=out/'sistema-pc.erofs'
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
assert sha(image)==meta['sha256'] and image.stat().st_size==meta['bytes']
assert sha(kernel)=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
def gpt_from_erofs(source, dest):
 # Synthetic Linux data partition; never read or write a physical drive.
 with source.open('rb') as f:
  f.seek(1024)
  if f.read(4)!=struct.pack('<I',0xe0f5e1e2):
   raise ValueError('La entrada no tiene la firma EROFS.')
 size=source.stat().st_size
 if not 0<size<4*1024**3: raise ValueError('EROFS fuera del limite FAT32.')
 sectors=(size+511)//512
 data_at=((2048+sectors+2047)//2048)*2048
 total=data_at+131072+34
 entries=bytearray(16384)
 linux=uuid.UUID('0fc63daf-8483-4772-8e79-3d69d8477de4').bytes_le
 disk_id=uuid.uuid4().bytes_le
 for i,first,last,label in ((0,2048,2048+sectors-1,'ULTRA-SISTEMA-A'),(1,data_at,total-34,'ULTRA-DATOS')):
  offset=i*128
  entries[offset:offset+16]=linux
  entries[offset+16:offset+32]=uuid.uuid4().bytes_le
  struct.pack_into('<QQ',entries,offset+32,first,last)
  name=label.encode('utf-16-le')
  entries[offset+56:offset+56+len(name)]=name
 with dest.open('xb') as out, source.open('rb') as src:
  out.truncate(total*512)
  mbr=bytearray(512);mbr[450]=0xee
  struct.pack_into('<II',mbr,454,1,total-1)
  struct.pack_into('<H',mbr,510,0xaa55);out.write(mbr)
  for here,other,table in ((1,total-1,2),(total-1,1,total-33)):
   h=bytearray(512);h[:8]=b'EFI PART'
   struct.pack_into('<II',h,8,0x10000,92)
   struct.pack_into('<QQQQ',h,24,here,other,34,total-34)
   h[56:72]=disk_id
   struct.pack_into('<QIII',h,72,table,128,128,zlib.crc32(entries))
   struct.pack_into('<I',h,16,zlib.crc32(h[:92]))
   out.seek(here*512);out.write(h)
   out.seek(table*512);out.write(entries)
  out.seek(2048*512)
  while chunk:=src.read(4*1024*1024):out.write(chunk)
 return dest

disk=gpt_from_erofs(image,out/'boot-candidate.img')
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu-boot.log').open('wb');serial=(out/'serial-boot.log').open('wb')
q=subprocess.Popen(['C:/Program Files/qemu/qemu-system-x86_64.exe','-machine','pc','-accel','whpx','-cpu','host','-smp','2','-m','2048',
    '-kernel',str(kernel),'-drive',f'file={disk},format=raw,if=virtio,snapshot=on',
    '-display','none','-nic','none','-no-reboot',
    '-serial',f'tcp:127.0.0.1:{port},server=on,wait=on'],creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS,stdout=qlog,stderr=qlog)
c=None;pending=b'';seq=0
def wait_for(pattern,seconds=120):
    global pending
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        m=re.search(pattern,pending)
        if m:
            result=pending[:m.start()];pending=pending[m.end():]
            return result,m
        if q.poll() is not None:raise RuntimeError('VM exited')
        try:
            data=c.recv(65536)
            if not data:raise RuntimeError('serial EOF')
            serial.write(data);serial.flush();pending+=data
        except socket.timeout:pass
    raise RuntimeError(repr(pending[-600:]))
def cmd(line,seconds=90):
    global seq
    seq+=1;mark=f'PERSIST-{seq}:'
    c.sendall((line+f"; printf '\\n{mark}%s\\n' \"$?\"\n").encode())
    data,match=wait_for((mark+r'(\d+)\r?\n').encode(),seconds)
    output=data.decode(errors='replace')
    print(output,flush=True)
    if int(match[1]):raise RuntimeError('guest test failed')
    return output
try:
    for _ in range(100):
        try:c=socket.create_connection(('127.0.0.1',port),timeout=1);break
        except OSError:
            if q.poll() is not None:raise RuntimeError('VM exited')
            time.sleep(.2)
    assert c; c.settimeout(.5);wait_for(b'ultra:~#')
    cmd('stty -echo')
    def arch(line,seconds=90):
        return cmd('ultra-entrar /usr/bin/bash -c '+shlex.quote(line),seconds)
    assert set(meta['payload'])=={'usr/local/bin/ultra-io-perfil','usr/local/libexec/ultra-preparar-limites'}
    for file_digest_path,digest in sorted(meta['payload'].items()):
        arch('sha256sum /'+file_digest_path+' | grep -F '+digest)
    arch('! /usr/local/bin/ultra io probar tubo-fuerte 30')
    arch('! /usr/local/bin/ultra io cache 1 0 test')
    proof=arch('/usr/bin/bash /usr/local/libexec/ultra-preparar-limites; test -r /sys/fs/cgroup/ultra-usuario/io.stat; cat /sys/fs/cgroup/ultra-usuario/cgroup.subtree_control')
    assert 'VERDE [IO]' in proof and 'io' in proof
    code="import runpy,json; p=runpy.run_path('/usr/local/bin/ultra-io-perfil'); l=runpy.run_path('/usr/local/bin/ultra-latencia'); m=p['measured_wait'](3,lambda:False,'vda',l); assert m['disk_intervals']>=2 and m['disk']=='vda'; print(json.dumps(m)); print('TUBO_COOPERACION_BOOT_PASS')"
    log=arch('python -B -I -c '+shlex.quote(code),20)
    assert 'TUBO_COOPERACION_BOOT_PASS' in log
    (out/'report-boot.txt').write_text(proof+'\n'+log,encoding='utf8')
finally:
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();serial.close()
