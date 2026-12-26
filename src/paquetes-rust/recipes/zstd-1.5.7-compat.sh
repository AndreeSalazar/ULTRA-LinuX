#!/bin/bash
# Zstandard compatibility export profile. Source stays pinned; explicit build-system adjustment.
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-zstd
ROOT="$PWD"
test "$(id -u)" = 1000
printf '%s  %s\n' eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3 zstd-1.5.7.tar.gz | sha256sum -c -
./ultra-pkg componer tools make-4.4.1-u1-x86_64.upkg 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d zlib-1.4-u1-x86_64.upkg a9df9927c023000707fb0de09fb823fa405d8edf8f16cd8fee35b6ba70d1fbf7 lz4-1.10.0-u1-x86_64.upkg 29b530e09dc08c4ff58356589a528d2b1598c940d1056ce79e82b6624505019e xz-5.8.5-u1-x86_64.upkg b3c7013ec22eb4f2f1f5fd8f2660482759e7eb504a2b68fdb1cd701c4098ec05
export PATH="$ROOT/tools/usr/bin:/usr/bin"
export CPPFLAGS="-I$ROOT/tools/usr/include"
export LDFLAGS="-L$ROOT/tools/usr/lib"
export LD_LIBRARY_PATH="$ROOT/tools/usr/lib"
MAKE="$ROOT/tools/usr/bin/make"
tar --no-same-owner --no-same-permissions -xzf zstd-1.5.7.tar.gz
cd zstd-1.5.7
# Arch's libzstd exposes internal and legacy APIs beyond the public default.
# Keep the upstream code, explicitly record the visibility change in the build.
test "$(grep -c -- '-fvisibility=hidden' lib/Makefile)" = 2
sed -i 's/-fvisibility=hidden/-fvisibility=default/g' lib/Makefile
opts=(HAVE_ZLIB=1 HAVE_LZMA=1 HAVE_LZ4=1 ZSTD_LEGACY_SUPPORT=1 ZSTD_LIB_DEPRECATED=1 ZSTD_LEGACY_MULTITHREADED_API=1)
"$MAKE" -j2 "${opts[@]}" > "$ROOT/zstd-build.log" 2>&1 || { tail -100 "$ROOT/zstd-build.log"; exit 1; }
stage="$ROOT/zstd-stage"
"$MAKE" install PREFIX=/usr LIBDIR=/usr/lib DESTDIR="$stage" "${opts[@]}" > "$ROOT/zstd-install.log" 2>&1 || { tail -100 "$ROOT/zstd-install.log"; exit 1; }
install -D -m644 LICENSE "$stage/usr/share/licenses/zstd/LICENSE"
install -D -m644 COPYING "$stage/usr/share/licenses/zstd/COPYING"
printf 'ULTRA Zstandard compatibility profile\n' > "$ROOT/sample"
ldd "$stage/usr/bin/zstd" | tee "$ROOT/ldd.txt"
for so in libz.so.1 liblz4.so.1 liblzma.so.5; do grep -F "$ROOT/tools/usr/lib/$so" "$ROOT/ldd.txt"; done
for fmt in zstd gzip xz lz4; do
 "$stage/usr/bin/zstd" -q --format="$fmt" -c "$ROOT/sample" > "$ROOT/$fmt.pack"
 "$stage/usr/bin/zstd" -q -d -c "$ROOT/$fmt.pack" > "$ROOT/$fmt.recovered"
 cmp "$ROOT/sample" "$ROOT/$fmt.recovered"
 echo "ULTRA_ZSTD_U2_FORMAT_PASS $fmt"
done
readelf -d "$stage/usr/lib/libzstd.so.1" | grep '(SONAME)'
nm -D --defined-only --with-symbol-versions /usr/lib/libzstd.so.1|awk 'NF>=3{print $3}'|sort -u > "$ROOT/old"
nm -D --defined-only --with-symbol-versions "$stage/usr/lib/libzstd.so.1"|awk 'NF>=3{print $3}'|sort -u > "$ROOT/new"
printf 'ULTRA_ZSTD_U2_SYMBOLS old=%s new=%s missing=%s\n' "$(wc -l < "$ROOT/old")" "$(wc -l < "$ROOT/new")" "$(comm -23 "$ROOT/old" "$ROOT/new"|wc -l)"
comm -23 "$ROOT/old" "$ROOT/new"
# Export experimental artifact regardless of coverage, report explicitly.
python -I -S "$ROOT/normalize.py" "$stage"
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/zstd-payload.tar" -C "$stage" usr
sha256sum "$ROOT/zstd-payload.tar"
echo ULTRA_ZSTD_U2_BUILD_PASS
