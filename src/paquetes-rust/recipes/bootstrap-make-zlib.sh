#!/bin/bash
# Transitional bootstrap. No network or root; all output under /tmp/ultra-family.
set -euo pipefail
export LC_ALL=C SOURCE_DATE_EPOCH=0 TZ=UTC
umask 022
cd /tmp/ultra-family
test "$(id -u)" = 1000
ROOT="$PWD"
printf '%s  %s\n' dd16fb1d67bfab79a72f5e8390735c49e3e8e70b4945a15ab1f81ddb78658fb3 make-4.4.1.tar.gz 02dd159783677a749c04adbdd02b55b8a2bcc7e054f51b76b549199a916ad584 zlib-1.4.tar.gz | sha256sum -c -
# Ownership from the verified image, not guessed from package names.
for name in bzip2 zlib zstd xz lz4; do
  set -- /var/lib/pacman/local/"$name"-*/files
  test "$#" = 1 && test -f "$1"
  printf 'ULTRA_OWNED_BEGIN %s\n' "$name"
  awk '/^%FILES%$/{f=1;next} /^%/{f=0} f && NF && $0 !~ /\/$/{print}' "$1"
  printf 'ULTRA_OWNED_END %s\n' "$name"
done
# Make did not appear in the runtime manifest; bootstrap from official sources.
tar --no-same-owner --no-same-permissions -xzf make-4.4.1.tar.gz
cd make-4.4.1
CFLAGS="-O2 -std=gnu11 -fstack-protector-strong -ffile-prefix-map=$PWD=/usr/src/make-4.4.1" ./configure --prefix=/usr --disable-nls --without-guile --disable-dependency-tracking > "$ROOT/make-configure.log" 2>&1 || { tail -80 "$ROOT/make-configure.log"; exit 1; }
sh build.sh > "$ROOT/make-build.log" 2>&1 || { tail -80 "$ROOT/make-build.log"; exit 1; }
test -x ./make
./make --version
MAKE="$PWD/make"
mkdir "$ROOT/make-check"
printf 'all: result\nresult:\n\tprintf ULTRA_MAKE_BOOTSTRAP_OK > result\n' > "$ROOT/make-check/Makefile"
"$MAKE" -C "$ROOT/make-check" -j2
test "$(cat "$ROOT/make-check/result")" = ULTRA_MAKE_BOOTSTRAP_OK
stage="$ROOT/make-stage"
install -D -m755 "$MAKE" "$stage/usr/bin/make"
install -D -m644 COPYING "$stage/usr/share/licenses/make/COPYING"
install -D -m644 doc/make.1 "$stage/usr/share/man/man1/make.1"
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/make-payload.tar" -C "$stage" usr
sha256sum "$ROOT/make-payload.tar"
echo ULTRA_MAKE_BOOTSTRAP_PASS
# Build zlib 1.4 with this newly built upstream Make, not a distro package.
cd "$ROOT"
build_zlib() {
 local tag=$1
 mkdir "$ROOT/$tag"
 tar --no-same-owner --no-same-permissions -xzf "$ROOT/zlib-1.4.tar.gz" -C "$ROOT/$tag"
 cd "$ROOT/$tag/zlib-1.4"
 CFLAGS="-O2 -fstack-protector-strong -D_FORTIFY_SOURCE=2 -ffile-prefix-map=$PWD=/usr/src/zlib-1.4" ./configure --prefix=/usr --libdir=/usr/lib > "$ROOT/$tag-configure.log" 2>&1 || { tail -80 "$ROOT/$tag-configure.log"; exit 1; }
 "$MAKE" -j2 > "$ROOT/$tag-build.log" 2>&1 || { tail -80 "$ROOT/$tag-build.log"; exit 1; }
 "$MAKE" test > "$ROOT/$tag-tests.log" 2>&1 || { cat "$ROOT/$tag-tests.log"; exit 1; }
 cat "$ROOT/$tag-tests.log"
 local stage="$ROOT/$tag/stage"
 "$MAKE" install DESTDIR="$stage" LDCONFIG=true > "$ROOT/$tag-install.log" 2>&1 || { tail -80 "$ROOT/$tag-install.log"; exit 1; }
 install -D -m644 LICENSE "$stage/usr/share/licenses/zlib/LICENSE"
 gzip -n -c "$stage/usr/share/man/man3/zlib.3" > "$stage/usr/share/man/man3/zlib.3.gz"
 chmod 644 "$stage/usr/share/man/man3/zlib.3.gz"
 LD_LIBRARY_PATH="$stage/usr/lib" /usr/bin/python -I -S -c 'import zlib; x=bytes(range(256))*4096; assert zlib.ZLIB_RUNTIME_VERSION=="1.4"; assert zlib.decompress(zlib.compress(x))==x; assert "/stage/usr/lib/libz.so" in open("/proc/self/maps").read(); print("ULTRA_ZLIB_PYTHON_1M_PASS",zlib.ZLIB_RUNTIME_VERSION)'
 readelf -d "$stage/usr/lib/libz.so.1" | grep '(SONAME)'
 # Compare all exported/versioned symbols, not just the SONAME.
 nm -D --defined-only --with-symbol-versions /usr/lib/libz.so.1 | awk 'NF>=3{print $3}' | sort -u > "$ROOT/old-zlib-symbols.txt"
 nm -D --defined-only --with-symbol-versions "$stage/usr/lib/libz.so.1" | awk 'NF>=3{print $3}' | sort -u > "$ROOT/$tag-symbols.txt"
 printf 'ULTRA_ZLIB_SYMBOL_COUNTS old=%s new=%s missing=%s\n' "$(wc -l < "$ROOT/old-zlib-symbols.txt")" "$(wc -l < "$ROOT/$tag-symbols.txt")" "$(comm -23 "$ROOT/old-zlib-symbols.txt" "$ROOT/$tag-symbols.txt" | wc -l)"
 comm -23 "$ROOT/old-zlib-symbols.txt" "$ROOT/$tag-symbols.txt"
 tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/$tag-payload.tar" -C "$stage" usr
 sha256sum "$ROOT/$tag-payload.tar"
 cd "$ROOT"
}
build_zlib zlib-first
build_zlib zlib-second
cmp "$ROOT/zlib-first-payload.tar" "$ROOT/zlib-second-payload.tar"
echo ULTRA_ZLIB_REPRO_PASS
mkdir /tmp/ultra-upstream
cp "$ROOT/bzip2-1.0.8.tar.gz" /tmp/ultra-upstream/
bash "$ROOT/bzip2-u2.sh"
cp /tmp/ultra-upstream/first/payload.tar "$ROOT/bzip2-payload.tar"
sha256sum "$ROOT/bzip2-payload.tar"
echo ULTRA_BZIP2_U2_COVERAGE_PASS
