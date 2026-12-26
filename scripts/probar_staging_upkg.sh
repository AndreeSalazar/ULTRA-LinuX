#!/bin/bash
set -euo pipefail
cd /tmp/ultra-upkg
p=bzip2-1.0.8-u1-x86_64.upkg
sha=3b1bbf8942041d8ab12d486be7173a02d3cc5713d34b561942fd67dbd8535ecd
test "$(id -u)" = 1000
before=$(sha256sum /usr/bin/bzip2)
./ultra-pkg verificar-paquete "$p"
./ultra-pkg preparar "$p" stage "$sha"
test -f stage/.ultra-stage-complete
test "$(readlink stage/usr/bin/bzcat)" = bzip2
test "$(readlink stage/usr/lib/libbz2.so.1.0)" = libbz2.so.1.0.8
test "$(stat -c %a stage/usr/bin/bzip2)" = 755
test "$(stat -c %a stage/usr/include/bzlib.h)" = 644
if ./ultra-pkg preparar "$p" stage "$sha"; then exit 7; fi
if ./ultra-pkg preparar "$p" bad-stage "$(printf '%064d' 0)"; then exit 8; fi
test ! -e bad-stage
printf 'ULTRA upstream round trip\n' > sample
LD_LIBRARY_PATH="$PWD/stage/usr/lib" stage/usr/bin/bzip2 -c sample > sample.bz2
LD_LIBRARY_PATH="$PWD/stage/usr/lib" stage/usr/bin/bzcat sample.bz2 > recovered
cmp sample recovered
test "$before" = "$(sha256sum /usr/bin/bzip2)"
echo ULTRA_PKG_STAGE_LINUX_PASS
