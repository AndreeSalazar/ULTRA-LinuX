#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-readline
ROOT="$PWD"
test "$(id -u)" = 1000
sha256sum -c sources.sha256
sha256sum sources.sha256
./ultra-pkg componer tools make-4.4.1-u1-x86_64.upkg 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d patch-2.8.1-u1-x86_64.upkg b89a313705613b3dc03e3076ce118ff57d58e67293331e8e679465e250d8c08a
export PATH="$ROOT/tools/usr/bin:/usr/bin"
MAKE="$ROOT/tools/usr/bin/make"
tar --no-same-owner --no-same-permissions -xzf readline-8.3.tar.gz
cd readline-8.3
for n in $(seq -w 001 006);do
    "$ROOT/tools/usr/bin/patch" --batch --forward --fuzz=0 -p0 < "$ROOT/readline83-$n" >> "$ROOT/patch.log" 2>&1 || { tail -70 "$ROOT/patch.log"; exit 1; }
done
cat patchlevel
run() { local log=$1; shift; "$@" > "$ROOT/$log.log" 2>&1 || { tail -80 "$ROOT/$log.log"; exit 1; }; }
run configure env MAKE="$MAKE" CFLAGS="-O2 -fstack-protector-strong -ffile-prefix-map=$PWD=/usr/src/readline-8.3.6" ./configure --prefix=/usr --libdir=/usr/lib --with-curses --enable-shared --enable-static
run build "$MAKE" -j2 SHLIB_LIBS=-lncursesw
STAGE="$ROOT/readline-stage"
run install "$MAKE" install SHLIB_LIBS=-lncursesw DESTDIR="$STAGE"
install -D -m644 COPYING "$STAGE/usr/share/licenses/readline/COPYING"
if [ -f "$STAGE/usr/share/info/dir" ]; then rm -- "$STAGE/usr/share/info/dir"; fi
if [ -f "$STAGE/usr/share/info/dir.old" ]; then rm -- "$STAGE/usr/share/info/dir.old"; fi
/usr/bin/python -I -S "$ROOT/normalize.py" "$STAGE"
for name in readline history;do
 old="/usr/lib/lib$name.so.8";new="$STAGE/usr/lib/lib$name.so.8"
 readelf -d "$new" | grep -F "(SONAME)" | grep -F "lib$name.so.8"
 nm -D --defined-only --with-symbol-versions "$old" | awk 'NF>=3{print $3}' | sort -u > "$ROOT/$name-old"
 nm -D --defined-only --with-symbol-versions "$new" | awk 'NF>=3{print $3}' | sort -u > "$ROOT/$name-new"
 comm -23 "$ROOT/$name-old" "$ROOT/$name-new" > "$ROOT/$name-missing"
 echo "ULTRA_READLINE_SYMBOLS $name old=$(wc -l < "$ROOT/$name-old") new=$(wc -l < "$ROOT/$name-new") missing=$(wc -l < "$ROOT/$name-missing")"
 cat "$ROOT/$name-missing"
 test ! -s "$ROOT/$name-missing"
 ldd "$new"
done
readelf -d "$STAGE/usr/lib/libreadline.so.8" | grep NEEDED | grep -F "libncursesw.so.6"
cd "$ROOT"
./ultra-pkg preparar bash-5.3.20-u1-x86_64.upkg bash-candidate 6d58618c7acb93ca40ee1b30e9324372c67e95c44bcd5fad8ea72875fe09f3d5
NEW="$ROOT/bash-candidate/usr/bin/bash"
LD_LIBRARY_PATH="$STAGE/usr/lib" ldd "$NEW" | tee "$ROOT/bindings.txt"
grep -F "$STAGE/usr/lib/libreadline.so.8" "$ROOT/bindings.txt"
grep -F "$STAGE/usr/lib/libhistory.so.8" "$ROOT/bindings.txt"
LD_LIBRARY_PATH="$STAGE/usr/lib" "$NEW" --version | head -1
LD_LIBRARY_PATH="$STAGE/usr/lib" /usr/bin/python -I -S "$ROOT/terminal-test.py" "$NEW"
echo 'ULTRA_OWNED_BEGIN readline'
awk '/^%FILES%$/{on=1;next} on&&/^%/{exit} on&&NF&&$0!~/\/$/{print}' /var/lib/pacman/local/readline-8.3.6-1/files
echo 'ULTRA_OWNED_END readline'
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/readline-payload.tar" -C "$STAGE" usr
sha256sum "$ROOT/readline-payload.tar"
echo ULTRA_READLINE_BUILD_PASS
