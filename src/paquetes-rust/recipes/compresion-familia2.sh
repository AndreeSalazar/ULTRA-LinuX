#!/bin/bash
# Family 2: compile upstream LZ4, XZ and Zstandard with upstream Make.
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-compress
ROOT="$PWD"
test "$(id -u)" = 1000
printf '%s  %s\n' 537512904744b35e232912055ccf8ec66d768639ff3abe5788d90d792ec5f48b lz4-1.10.0.tar.gz 7393bd41ebac79c9817547f27b599a55db5574978f5902453f5a9e6665fec789 xz-5.8.5.tar.gz eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3 zstd-1.5.7.tar.gz | sha256sum -c -
./ultra-pkg componer tools make-4.4.1-u1-x86_64.upkg 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d zlib-1.4-u1-x86_64.upkg a9df9927c023000707fb0de09fb823fa405d8edf8f16cd8fee35b6ba70d1fbf7
export PATH="$ROOT/tools/usr/bin:/usr/bin"
MAKE="$ROOT/tools/usr/bin/make"
"$MAKE" --version
run() {
 local log=$1; shift
 "$@" > "$ROOT/$log.log" 2>&1 || { tail -100 "$ROOT/$log.log"; exit 1; }
}
normalize() {
 /usr/bin/python -I -S "$ROOT/normalize.py" "$1"
}
archive() {
 local stage=$1 name=$2
 normalize "$stage"
 tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/$name-payload.tar" -C "$stage" usr
 sha256sum "$ROOT/$name-payload.tar"
}
symbols(){
 local name=$1 old=$2 new=$3
 readelf -d "$new" | grep '(SONAME)'
 nm -D --defined-only --with-symbol-versions "$old" | awk 'NF>=3{print $3}' | sort -u > "$ROOT/$name-old-symbols"
 nm -D --defined-only --with-symbol-versions "$new" | awk 'NF>=3{print $3}' | sort -u > "$ROOT/$name-new-symbols"
 printf 'ULTRA_SYMBOLS %s old=%s new=%s missing=%s\n' "$name" "$(wc -l < "$ROOT/$name-old-symbols")" "$(wc -l < "$ROOT/$name-new-symbols")" "$(comm -23 "$ROOT/$name-old-symbols" "$ROOT/$name-new-symbols"|wc -l)"
 comm -23 "$ROOT/$name-old-symbols" "$ROOT/$name-new-symbols"
}
printf 'ULTRA family compression 1234567890\n' > "$ROOT/sample"
# LZ4 upstream source, matching installed version.
tar --no-same-owner --no-same-permissions -xzf lz4-1.10.0.tar.gz
cd lz4-1.10.0
LZ4_STAGE="$ROOT/lz4-stage"
run lz4-build "$MAKE" -j2
run lz4-install "$MAKE" install PREFIX=/usr LIBDIR=/usr/lib DESTDIR="$LZ4_STAGE"
install -D -m644 LICENSE "$LZ4_STAGE/usr/share/licenses/lz4/LICENSE"
install -D -m644 lib/LICENSE "$LZ4_STAGE/usr/share/licenses/lz4/lib-LICENSE"
"$LZ4_STAGE/usr/bin/lz4" -q -c "$ROOT/sample" > "$ROOT/sample.lz4"
"$LZ4_STAGE/usr/bin/lz4" -q -d -c "$ROOT/sample.lz4" > "$ROOT/lz4-recovered"
cmp "$ROOT/sample" "$ROOT/lz4-recovered"
symbols lz4 /usr/lib/liblz4.so.1 "$LZ4_STAGE/usr/lib/liblz4.so.1"
archive "$LZ4_STAGE" lz4
echo ULTRA_LZ4_PASS
# XZ updated, official signature verified before entering isolated VM.
cd "$ROOT"
tar --no-same-owner --no-same-permissions -xzf xz-5.8.5.tar.gz
cd xz-5.8.5
XZ_STAGE="$ROOT/xz-stage"
run xz-configure env MAKE="$MAKE" CFLAGS="-O2 -fstack-protector-strong -ffile-prefix-map=$PWD=/usr/src/xz-5.8.5" ./configure --prefix=/usr --libdir=/usr/lib --disable-nls --disable-dependency-tracking
run xz-build "$MAKE" -j2
run xz-check "$MAKE" -j2 check
grep -E '^(# )?(PASS|FAIL|SKIP|TOTAL|ERROR|XFAIL|XPASS)' "$ROOT/xz-check.log" | tail -25 || true
run xz-install "$MAKE" install DESTDIR="$XZ_STAGE"
for f in COPYING COPYING.0BSD COPYING.GPLv2 COPYING.GPLv3 COPYING.LGPLv2.1; do install -D -m644 "$f" "$XZ_STAGE/usr/share/licenses/xz/$f"; done
LD_LIBRARY_PATH="$XZ_STAGE/usr/lib" "$XZ_STAGE/usr/bin/xz" -T2 -c "$ROOT/sample" > "$ROOT/sample.xz"
LD_LIBRARY_PATH="$XZ_STAGE/usr/lib" "$XZ_STAGE/usr/bin/xz" -d -c "$ROOT/sample.xz" > "$ROOT/xz-recovered"
cmp "$ROOT/sample" "$ROOT/xz-recovered"
symbols xz /usr/lib/liblzma.so.5 "$XZ_STAGE/usr/lib/liblzma.so.5"
archive "$XZ_STAGE" xz
echo ULTRA_XZ_PASS
# Zstd must actually use new independent LZ4/XZ/zlib, not distro libraries.
cd "$ROOT"
tar --no-same-owner --no-same-permissions -xzf zstd-1.5.7.tar.gz
cd zstd-1.5.7
ZSTD_STAGE="$ROOT/zstd-stage"
export CPPFLAGS="-I$ROOT/tools/usr/include -I$LZ4_STAGE/usr/include -I$XZ_STAGE/usr/include"
export LDFLAGS="-L$ROOT/tools/usr/lib -L$LZ4_STAGE/usr/lib -L$XZ_STAGE/usr/lib"
export LD_LIBRARY_PATH="$ROOT/tools/usr/lib:$LZ4_STAGE/usr/lib:$XZ_STAGE/usr/lib"
run zstd-build "$MAKE" -j2 HAVE_ZLIB=1 HAVE_LZMA=1 HAVE_LZ4=1
run zstd-install "$MAKE" install PREFIX=/usr LIBDIR=/usr/lib DESTDIR="$ZSTD_STAGE" HAVE_ZLIB=1 HAVE_LZMA=1 HAVE_LZ4=1
install -D -m644 LICENSE "$ZSTD_STAGE/usr/share/licenses/zstd/LICENSE"
install -D -m644 COPYING "$ZSTD_STAGE/usr/share/licenses/zstd/COPYING"
ldd "$ZSTD_STAGE/usr/bin/zstd" | tee "$ROOT/zstd-ldd.txt"
grep -F "$ROOT/tools/usr/lib/libz.so" "$ROOT/zstd-ldd.txt"
grep -F "$LZ4_STAGE/usr/lib/liblz4.so" "$ROOT/zstd-ldd.txt"
grep -F "$XZ_STAGE/usr/lib/liblzma.so" "$ROOT/zstd-ldd.txt"
for fmt in zstd gzip xz lz4; do
 "$ZSTD_STAGE/usr/bin/zstd" -q --format="$fmt" -c "$ROOT/sample" > "$ROOT/zstd-$fmt.pack"
 "$ZSTD_STAGE/usr/bin/zstd" -q -d -c "$ROOT/zstd-$fmt.pack" > "$ROOT/zstd-$fmt.recovered"
 cmp "$ROOT/sample" "$ROOT/zstd-$fmt.recovered"
 echo "ULTRA_ZSTD_FORMAT_PASS $fmt"
done
symbols zstd /usr/lib/libzstd.so.1 "$ZSTD_STAGE/usr/lib/libzstd.so.1"
archive "$ZSTD_STAGE" zstd
echo ULTRA_ZSTD_PASS
