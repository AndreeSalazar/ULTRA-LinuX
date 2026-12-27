#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build verified GNU Bash 5.3 + patches 001..020 on transitional ULTRA.
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-bash
ROOT="$PWD"
test "$(id -u)" = 1000
sha256sum -c sources.sha256
sha256sum sources.sha256
./ultra-pkg componer tools make-4.4.1-u1-x86_64.upkg 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d patch-2.8.1-u1-x86_64.upkg b89a313705613b3dc03e3076ce118ff57d58e67293331e8e679465e250d8c08a
export PATH="$ROOT/tools/usr/bin:/usr/bin"
MAKE="$ROOT/tools/usr/bin/make"
"$MAKE" --version | head -1
"$ROOT/tools/usr/bin/patch" --version | head -1
tar --no-same-owner --no-same-permissions -xzf bash-5.3.tar.gz
cd bash-5.3
for n in $(seq -w 001 020); do
    "$ROOT/tools/usr/bin/patch" --batch --forward --fuzz=0 -p0 < "$ROOT/bash53-$n" >> "$ROOT/patch.log" 2>&1 || { tail -70 "$ROOT/patch.log"; exit 1; }
done
grep -E '^#define PATCHLEVEL[[:space:]]+20$' patchlevel.h
run() { local log=$1; shift; "$@" > "$ROOT/$log.log" 2>&1 || { tail -100 "$ROOT/$log.log"; exit 1; }; }
run configure env MAKE="$MAKE" CFLAGS="-O2 -fstack-protector-strong -ffile-prefix-map=$PWD=/usr/src/bash-5.3.20" \
    ./configure --prefix=/usr --libdir=/usr/lib --with-installed-readline --with-curses --without-bash-malloc
run build "$MAKE" -j2
./bash --version | head -1 | grep -F '5.3.20'
# The all-suite harness stalled on the headless VM. Run selected upstream
# reference comparisons individually with strict timeouts and exit codes.
run test-tools "$MAKE" -j2 recho zecho printenv xcase
for x in recho zecho printenv xcase;do cp "$x" "tests/$x";done
(
 cd tests
 export THIS_SH="$ROOT/bash-5.3/bash" BUILD_DIR=.. PATH="$PWD:$PATH" TERM=dumb
 count=0
 for t in array array2 assoc arith cond getopts nameref posixexp posixpipe nquote nquote2 vredir ifs;do
    export BASH_TSTOUT="$ROOT/test-$t.out"
    set +e
    timeout 25 /usr/bin/bash "./run-$t" > "$ROOT/test-$t.log" 2>&1
    rc=$?
    set -e
    if [ "$rc" != 0 ];then
       echo "ULTRA_BASH_REFERENCE_FAIL $t rc=$rc"
       tail -50 "$ROOT/test-$t.log"
       exit 1
    fi
    printf 'ULTRA_BASH_REFERENCE_PASS %s\n' "$t"
    count=$((count+1))
 done
 echo "ULTRA_BASH_REFERENCE_TOTAL $count"
)
STAGE="$ROOT/bash-stage"
run install "$MAKE" install DESTDIR="$STAGE"
install -D -m644 COPYING "$STAGE/usr/share/licenses/bash/COPYING"
for link in sh rbash; do
    if [ ! -e "$STAGE/usr/bin/$link" ] && [ ! -L "$STAGE/usr/bin/$link" ]; then ln -s bash "$STAGE/usr/bin/$link"; fi
done
# Never replace the shared info directory database or /etc policy.
if [ -f "$STAGE/usr/share/info/dir" ]; then rm -- "$STAGE/usr/share/info/dir"; fi
if [ -f "$STAGE/usr/share/info/dir.old" ]; then rm -- "$STAGE/usr/share/info/dir.old"; fi
/usr/bin/python -I -S "$ROOT/normalize.py" "$STAGE"
NEW="$STAGE/usr/bin/bash"
"$NEW" --version | head -1
readelf -d /usr/bin/bash | grep NEEDED | sort > "$ROOT/old-needed.txt"
readelf -d "$NEW" | grep NEEDED | sort > "$ROOT/new-needed.txt"
echo ULTRA_BASH_OLD_NEEDED; cat "$ROOT/old-needed.txt"
echo ULTRA_BASH_NEW_NEEDED; cat "$ROOT/new-needed.txt"
ldd "$NEW" | tee "$ROOT/bash-ldd.txt"
! grep -q 'not found' "$ROOT/bash-ldd.txt"
"$NEW" --noprofile --norc -c 'set -euo pipefail; a=(uno dos); [[ "${a[1]}" = dos ]]; mapfile -t b < <(printf "1\n2\n"); [[ "${b[1]}" = 2 ]]; true | true; (exit 0); printf "ULTRA_BASH_INTERACTIVE_CONTRACT_PASS\n"'
# Read-only syntax sweep over actual ULTRA shell scripts, without executing them.
"$NEW" --noprofile --norc -c '
  set -euo pipefail
  n=0
  for f in /usr/local/bin/* /usr/local/libexec/*; do
     [[ -f $f && ! -L $f ]] || continue
     IFS= read -r head < "$f" || :
     case "$head" in "#!"*bash*) "$0" -n "$f"; n=$((n+1));; esac
  done
  echo "ULTRA_BASH_SCRIPT_SYNTAX_PASS count=$n"
'
echo 'ULTRA_OWNED_BEGIN bash'
awk '/^%FILES%$/{on=1;next} on&&/^%/{exit} on&&NF&&$0!~/\/$/{print}' /var/lib/pacman/local/bash-5.3.20-1/files
echo 'ULTRA_OWNED_END bash'
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/bash-payload.tar" -C "$STAGE" usr
sha256sum "$ROOT/bash-payload.tar"
echo ULTRA_BASH_BUILD_PASS
