#!/bin/bash
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-xz-nls
ROOT="$PWD"
test "$(id -u)" = 1000
printf '%s  %s\n' 7393bd41ebac79c9817547f27b599a55db5574978f5902453f5a9e6665fec789 xz-5.8.5.tar.gz | sha256sum -c -
./ultra-pkg preparar make-4.4.1-u1-x86_64.upkg tools 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d
export PATH="$ROOT/tools/usr/bin:/usr/bin"
MAKE="$ROOT/tools/usr/bin/make"
tar --no-same-owner --no-same-permissions -xzf xz-5.8.5.tar.gz
cd xz-5.8.5
stage="$ROOT/xz-stage"
MAKE="$MAKE" CFLAGS="-O2 -fstack-protector-strong -ffile-prefix-map=$PWD=/usr/src/xz-5.8.5" ./configure --prefix=/usr --libdir=/usr/lib --enable-nls --disable-dependency-tracking > "$ROOT/configure.log" 2>&1 || { tail -100 "$ROOT/configure.log"; exit 1; }
grep -E 'ENABLE_NLS 1' config.h
"$MAKE" -j2 > "$ROOT/build.log" 2>&1 || { tail -100 "$ROOT/build.log"; exit 1; }
"$MAKE" -j2 check > "$ROOT/check.log" 2>&1 || { tail -100 "$ROOT/check.log"; exit 1; }
grep -E '^(# )?(PASS|FAIL|SKIP|TOTAL|ERROR|XFAIL|XPASS)' "$ROOT/check.log" | tail -25 || true
"$MAKE" install DESTDIR="$stage" > "$ROOT/install.log" 2>&1 || { tail -100 "$ROOT/install.log"; exit 1; }
for f in COPYING COPYING.0BSD COPYING.GPLv2 COPYING.GPLv3 COPYING.LGPLv2.1; do install -D -m644 "$f" "$stage/usr/share/licenses/xz/$f"; done
test -f "$stage/usr/share/locale/es/LC_MESSAGES/xz.mo"
/usr/bin/python -I -S -c 'import gettext,sys; g=gettext.translation("xz",localedir=sys.argv[1],languages=["es"]); print("ULTRA_XZ_SPANISH_CATALOG_PASS",len(g._catalog)); assert len(g._catalog)>50' "$stage/usr/share/locale"
readelf -Ws "$stage/usr/bin/xz" > "$ROOT/xz-symbols.txt"
grep -m1 gettext "$ROOT/xz-symbols.txt"
nm -D --defined-only --with-symbol-versions /usr/lib/liblzma.so.5|awk 'NF>=3{print $3}'|sort -u > "$ROOT/old"
nm -D --defined-only --with-symbol-versions "$stage/usr/lib/liblzma.so.5"|awk 'NF>=3{print $3}'|sort -u > "$ROOT/new"
printf 'ULTRA_XZ_NLS_SYMBOLS old=%s new=%s missing=%s\n' "$(wc -l < "$ROOT/old")" "$(wc -l < "$ROOT/new")" "$(comm -23 "$ROOT/old" "$ROOT/new"|wc -l)"
test "$(comm -23 "$ROOT/old" "$ROOT/new"|wc -l)" = 0
printf 'ULTRA localized XZ\n' > "$ROOT/sample"
LD_LIBRARY_PATH="$stage/usr/lib" "$stage/usr/bin/xz" -c "$ROOT/sample" > "$ROOT/sample.xz"
LD_LIBRARY_PATH="$stage/usr/lib" "$stage/usr/bin/xz" -dc "$ROOT/sample.xz" > "$ROOT/recovered"
cmp "$ROOT/sample" "$ROOT/recovered"
python -I -S "$ROOT/normalize.py" "$stage"
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/xz-payload.tar" -C "$stage" usr
sha256sum "$ROOT/xz-payload.tar"
echo ULTRA_XZ_NLS_PASS
