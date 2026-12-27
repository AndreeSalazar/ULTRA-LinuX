#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# ULTRA/PATCH: verified upstream build-tool candidate, never installed in /.
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-patch
ROOT="$PWD"
test "$(id -u)" = 1000
printf '%s  %s\n' 3240c7959c5347c8ed347e3c4201c0337bf4240d5cf09d68889e58eeaba30e17 patch-2.8.1.tar.xz | sha256sum -c -
sha256sum -c sources.sha256
./ultra-pkg preparar make-4.4.1-u1-x86_64.upkg tools 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d
export PATH="$ROOT/tools/usr/bin:/usr/bin"
MAKE="$ROOT/tools/usr/bin/make"
tar --no-same-owner --no-same-permissions -xJf patch-2.8.1.tar.xz
cd patch-2.8.1
run() { local log=$1; shift; "$@" > "$ROOT/$log.log" 2>&1 || { tail -100 "$ROOT/$log.log"; exit 1; }; }
run configure env MAKE="$MAKE" CFLAGS="-O2 -fstack-protector-strong -ffile-prefix-map=$PWD=/usr/src/patch-2.8.1" ./configure --prefix=/usr --disable-nls
run build "$MAKE" -j2
run check timeout 180 "$MAKE" -j2 check
grep -E '^(# )?(TOTAL|PASS|SKIP|XFAIL|FAIL|XPASS|ERROR):' "$ROOT/check.log" | tail -12 || :
STAGE="$ROOT/patch-stage"
run install "$MAKE" install DESTDIR="$STAGE"
install -D -m644 COPYING "$STAGE/usr/share/licenses/patch/COPYING"
NEW="$STAGE/usr/bin/patch"
"$NEW" --version | head -1 | grep -F '2.8.1'
ldd "$NEW" | tee "$ROOT/patch-ldd.txt"
! grep -q 'not found' "$ROOT/patch-ldd.txt"
cd "$ROOT"
tar --no-same-owner --no-same-permissions -xzf bash-5.3.tar.gz
cd bash-5.3
for n in $(seq -w 001 020); do
    "$NEW" --batch --forward --fuzz=0 -p0 < "$ROOT/bash53-$n" >> "$ROOT/patch-series.log" 2>&1 || { tail -70 "$ROOT/patch-series.log"; exit 1; }
done
grep -E '^#define PATCHLEVEL[[:space:]]+20$' patchlevel.h
if grep -qi 'fuzz' "$ROOT/patch-series.log";then echo 'Approximate match rejected';exit 1;fi
echo ULTRA_PATCH_20_REAL_PATCHES_PASS
/usr/bin/python -I -S "$ROOT/normalize.py" "$STAGE"
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/patch-payload.tar" -C "$STAGE" usr
sha256sum "$ROOT/patch-payload.tar"
echo ULTRA_PATCH_BUILD_PASS
