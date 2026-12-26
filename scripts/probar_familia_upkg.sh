#!/bin/bash
set -euo pipefail
cd /tmp/ultra-upkg
test "$(id -u)" = 1000
m=make-4.4.1-u1-x86_64.upkg; mh=74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d
z=zlib-1.4-u1-x86_64.upkg; zh=a9df9927c023000707fb0de09fb823fa405d8edf8f16cd8fee35b6ba70d1fbf7
b=bzip2-1.0.8-u2-x86_64.upkg; bh=d3fc26a2257a96c4e73e68484d62c81478770e2c9e837c12d3cd8cccbc68e320
c=collision-test.upkg; ch=4c47524df5ec03ce204fde2a7f0078284bb2e9ec6d32fe93d79fe0b271d550cf
i=mixed-arch-test.upkg; ih=43e8d06de904c4faa33000048cd9f40c6ac0add4cf4c3a625c3867d85f83a7c2
before=$(sha256sum /usr/bin/bzip2 /usr/lib/libbz2.so.1.0 /usr/lib/libz.so.1)
./ultra-pkg componer family "$m" "$mh" "$z" "$zh" "$b" "$bh"
test "$(wc -l < family/.ultra-stage-complete)" = 3
test -x family/usr/bin/make
test "$(readlink family/usr/lib/libbz2.so.1)" = libbz2.so.1.0.8
test "$(readlink family/usr/lib/libz.so.1)" = libz.so.1.4
printf 'all:\n\tprintf MAKE_FAMILY_OK > result\n' > Makefile
family/usr/bin/make -j2
test "$(cat result)" = MAKE_FAMILY_OK
LD_LIBRARY_PATH="$PWD/family/usr/lib" /usr/bin/python -I -S -c 'import zlib,bz2; x=bytes(range(256))*4096; assert zlib.ZLIB_RUNTIME_VERSION=="1.4"; assert zlib.decompress(zlib.compress(x))==x; assert bz2.decompress(bz2.compress(x))==x; m=open("/proc/self/maps").read(); assert "/family/usr/lib/libz.so" in m and "/family/usr/lib/libbz2.so" in m; print("FAMILY_PYTHON_BOTH_LIBS_PASS",zlib.ZLIB_RUNTIME_VERSION)'
PKG_CONFIG_LIBDIR="$PWD/family/usr/lib/pkgconfig" /usr/bin/pkgconf --modversion zlib bzip2
if ./ultra-pkg componer family "$m" "$mh"; then exit 8; fi
if ./ultra-pkg componer invalid-duplicate "$b" "$bh" "$b" "$bh"; then exit 9; fi
if ./ultra-pkg componer invalid-collision "$b" "$bh" "$c" "$ch"; then exit 10; fi
if ./ultra-pkg componer invalid-arch "$b" "$bh" "$i" "$ih"; then exit 11; fi
if ./ultra-pkg componer invalid-hash "$z" "$(printf '%064d' 0)"; then exit 12; fi
for d in invalid-duplicate invalid-collision invalid-arch invalid-hash; do test ! -e "$d"; done
test "$before" = "$(sha256sum /usr/bin/bzip2 /usr/lib/libbz2.so.1.0 /usr/lib/libz.so.1)"
echo ULTRA_PKG_FAMILY_LINUX_PASS
