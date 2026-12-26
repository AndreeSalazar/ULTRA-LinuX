#!/bin/bash
set -euo pipefail
cd /tmp/ultra-upkg
ROOT="$PWD"
test "$(id -u)" = 1000
# This list is generated from the host's explicitly verified signed lab catalog.
source verified-pairs.sh
before=$(sha256sum /usr/bin/bzip2 /usr/lib/libbz2.so.1.0 /usr/lib/libz.so.1 /usr/lib/liblz4.so.1 /usr/lib/liblzma.so.5 /usr/lib/libzstd.so.1)
./ultra-pkg componer family "${PAIRS[@]}"
test "$(wc -l < family/.ultra-stage-complete)" = 6
export LD_LIBRARY_PATH="$ROOT/family/usr/lib"
export PATH="$ROOT/family/usr/bin:/usr/bin"
p="$ROOT/family/usr/bin"
/usr/bin/python -I -S -c 'import zlib,bz2,lzma; x=bytes(range(256))*4096; assert zlib.ZLIB_RUNTIME_VERSION=="1.4"; assert zlib.decompress(zlib.compress(x))==x; assert bz2.decompress(bz2.compress(x))==x; assert lzma.decompress(lzma.compress(x))==x; m=open("/proc/self/maps").read(); assert all("/family/usr/lib/"+n in m for n in ("libz.so","libbz2.so","liblzma.so")); open("sample","wb").write(x); print("ULTRA_FULL_FAMILY_PYTHON_PASS",len(x))'
"$p/bzip2" -c sample > sample.bz2; "$p/bzip2" -dc sample.bz2 > recovered; cmp sample recovered
"$p/lz4" -qc sample > sample.lz4; "$p/lz4" -qdc sample.lz4 > recovered; cmp sample recovered
"$p/xz" -T2 -c sample > sample.xz; "$p/xz" -dc sample.xz > recovered; cmp sample recovered
for format in zstd gzip xz lz4; do
 "$p/zstd" -q --format="$format" -c sample > "sample.$format.pack"
 "$p/zstd" -qdc "sample.$format.pack" > recovered
 cmp sample recovered
 echo "ULTRA_FULL_FAMILY_ZSTD_PASS $format"
done
"$p/pzstd" -p 2 -c sample > sample.pzst; "$p/pzstd" -dc sample.pzst > recovered; cmp sample recovered
PKG_CONFIG_LIBDIR="$ROOT/family/usr/lib/pkgconfig" /usr/bin/pkgconf --modversion zlib bzip2 liblz4 liblzma libzstd
/usr/bin/python -I -S -c 'import gettext; g=gettext.translation("xz",localedir="family/usr/share/locale",languages=["es"]); assert len(g._catalog)>50; print("ULTRA_FAMILY_SPANISH_PASS",len(g._catalog))'
ldd "$p/zstd"
ldd "$p/pzstd"
printf 'all:\n\tprintf family > make-result\n' > Makefile; "$p/make" -j2; test "$(cat make-result)" = family
test "$before" = "$(sha256sum /usr/bin/bzip2 /usr/lib/libbz2.so.1.0 /usr/lib/libz.so.1 /usr/lib/liblz4.so.1 /usr/lib/liblzma.so.5 /usr/lib/libzstd.so.1)"
echo ULTRA_PKG_COMPLETE_COMPRESSION_FAMILY_PASS
