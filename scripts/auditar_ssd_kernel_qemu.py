# SPDX-License-Identifier: GPL-2.0-only
#!/usr/bin/env python3
"""Read-only audit of deployed ULTRA kernel storage and memory capabilities."""
import hashlib,pathlib,re,socket,subprocess,tarfile,time,shlex

ROOT=pathlib.Path(__file__).resolve().parents[1]
BUILD=ROOT/'build'
disk=BUILD/'ultra-e-menu-057-20261227-110459/boot-candidate.img'
kernel=BUILD/'grafito-menu-039/ULTRA-PC.EFI'
assert disk.is_file()
with pathlib.Path('A:/EFI/ULTRA/ULTRA-PC.EFI').open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
with kernel.open('rb') as f:
    assert hashlib.file_digest(f,'sha256').hexdigest()=='11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12'
out=BUILD/('ssd-capacidades-'+time.strftime('%Y%m%d-%H%M%S'));out.mkdir()
print(out,flush=True)
with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
qlog=(out/'qemu.log').open('wb');serial=(out/'serial.log').open('wb')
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
    audit="""set -e
printf 'KERNEL '; uname -r
if test -r /proc/config.gz; then
  zcat /proc/config.gz | grep -E '^(CONFIG_(BLK_CGROUP|BLK_WBT|BLK_WBT_MQ|CGROUP_WRITEBACK|BLK_CGROUP_IOCOST|BLK_CGROUP_IOLATENCY|IOSCHED_BFQ|MQ_IOSCHED_KYBER|MQ_IOSCHED_DEADLINE|PSI|ZRAM|ZSWAP|SWAP|LRU_GEN|LRU_GEN_ENABLED|IO_URING|MEMCG|TRANSPARENT_HUGEPAGE|EXT4_FS|EROFS_FS|EROFS_FS_ZIP|IKCONFIG_PROC|BPF|BPF_SYSCALL|FTRACE|SATA_AHCI|BLK_DEV_NVME)=|# CONFIG_(BLK_CGROUP|BLK_WBT|BLK_WBT_MQ|CGROUP_WRITEBACK|BLK_CGROUP_IOCOST|BLK_CGROUP_IOLATENCY|IOSCHED_BFQ|MQ_IOSCHED_KYBER|MQ_IOSCHED_DEADLINE|PSI|ZRAM|ZSWAP|SWAP|LRU_GEN|LRU_GEN_ENABLED|IO_URING|MEMCG|TRANSPARENT_HUGEPAGE|EXT4_FS|EROFS_FS|EROFS_FS_ZIP|IKCONFIG_PROC|BPF|BPF_SYSCALL|FTRACE|SATA_AHCI|BLK_DEV_NVME) is not set)' || true
else echo CONFIG_PROC_UNAVAILABLE; fi
for p in /sys/kernel/mm/lru_gen/enabled /sys/module/zswap/parameters/enabled /sys/class/zram-control/hot_add /proc/sys/kernel/io_uring_disabled /proc/swaps /sys/block/vda/queue/scheduler /sys/block/vda/queue/wbt_lat_usec /sys/block/vda/queue/nr_requests /sys/block/vda/queue/read_ahead_kb; do
  # hot_add is side-effectful on read; never read it.
  if test "$p" = /sys/class/zram-control/hot_add; then
    if test -e "$p"; then echo "$p PRESENT_READ_SKIPPED"; else echo "$p NA"; fi
  elif test -r "$p"; then printf '%s ' "$p"; cat "$p"; else echo "$p NA"; fi
done
mkdir -p /tmp/ultra-audit-cg
mount -t cgroup2 -o nosuid,nodev,noexec cgroup2 /tmp/ultra-audit-cg
trap 'umount /tmp/ultra-audit-cg' EXIT
printf 'CGROUP '; cat /tmp/ultra-audit-cg/cgroup.controllers
echo SSD_KERNEL_CAPABILITIES_PASS
"""
    report=cmd("ultra-entrar /usr/bin/bash -c "+shlex.quote(audit))
    assert "SSD_KERNEL_CAPABILITIES_PASS" in report
    (out/"report.txt").write_text(report,encoding="utf8")
finally:
    if c:
        try:c.sendall(b'poweroff\n');q.wait(timeout=12)
        except (OSError,subprocess.TimeoutExpired):pass
        c.close()
    if q.poll() is None:q.terminate();q.wait(timeout=10)
    qlog.close();serial.close()
