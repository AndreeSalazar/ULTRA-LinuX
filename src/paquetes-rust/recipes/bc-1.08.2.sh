#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Disposable, unprivileged laboratory build of GNU bc 1.08.2.
set -euo pipefail
cd /tmp/ultra-bc
test "$(id -u)" = 1000
printf '%s  %s\n' ae470fec429775653e042015edc928d07c8c3b2fc59765172a330d3d87785f86 bc-1.08.2.tar.gz | sha256sum -c -
./ultra-pkg preparar make-4.4.1-u1-x86_64.upkg /tmp/ultra-bc/make-stage 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d
export PATH="/tmp/ultra-bc/make-stage/usr/bin:$PATH"
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=1748205241
umask 022
tar -xf bc-1.08.2.tar.gz
cd bc-1.08.2
./configure --prefix=/usr --without-readline > /tmp/ultra-bc/configure.log 2>&1 || { tail -50 /tmp/ultra-bc/configure.log; exit 1; }
# GNU ships the actual generated Info manuals in the signed source. Do not regenerate them with unavailable Texinfo.
sha256sum doc/bc.info doc/dc.info > /tmp/ultra-bc/manuals.sha256
touch doc/bc.info doc/dc.info
make -j2 > /tmp/ultra-bc/build.log 2>&1 || { tail -70 /tmp/ultra-bc/build.log; exit 1; }
make check > /tmp/ultra-bc/check.log 2>&1 || { tail -80 /tmp/ultra-bc/check.log; exit 1; }
tail -25 /tmp/ultra-bc/check.log
sha256sum -c /tmp/ultra-bc/manuals.sha256
stage=/tmp/ultra-bc/bc-stage
make install DESTDIR="$stage" > /tmp/ultra-bc/install.log 2>&1 || { tail -50 /tmp/ultra-bc/install.log; exit 1; }
install -D -m0644 COPYING "$stage/usr/share/licenses/bc/COPYING"
printf '%s\n' 'scale=30;1/7' '2^128' 'sqrt(144)' | "$stage/usr/bin/bc" > /tmp/ultra-bc/result
grep -Fx '.142857142857142857142857142857' /tmp/ultra-bc/result
grep -Fx '340282366920938463463374607431768211456' /tmp/ultra-bc/result
grep -Fx '12.000000000000000000000000000000' /tmp/ultra-bc/result
printf '2 128 ^ p\n' | "$stage/usr/bin/dc" | grep -Fx '340282366920938463463374607431768211456'
readelf -d "$stage/usr/bin/bc" | grep NEEDED
readelf -d "$stage/usr/bin/dc" | grep NEEDED
# install-info creates a shared directory index; do not include it in this package.
if [[ -f "$stage/usr/share/info/dir" ]]; then rm -- "$stage/usr/share/info/dir"; fi
cd "$stage"
find usr -type f -exec chmod a-s,a-t,go-w {} +
find usr -type f -print | LC_ALL=C sort
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cf /tmp/ultra-bc/bc-payload.tar usr
sha256sum /tmp/ultra-bc/bc-payload.tar
echo ULTRA_BC_BUILD_PASS
