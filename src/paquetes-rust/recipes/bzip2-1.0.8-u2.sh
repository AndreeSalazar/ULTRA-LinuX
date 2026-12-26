#!/bin/bash
# Build only verified upstream files in a disposable non-root VM staging tree.
set -euo pipefail
export LC_ALL=C SOURCE_DATE_EPOCH=1563040227
umask 022
cd /tmp/ultra-upstream
archive=/tmp/ultra-upstream/bzip2-1.0.8.tar.gz
printf '%s  %s\n' ab5a03176ee106d3f0fa90e381da478ddae405918153cca248e682cd0c4a2269 "$archive" | sha256sum -c -
build_one() {
    local folder=$1
    mkdir "$folder"
    tar --no-same-owner --no-same-permissions -xzf "$archive" -C "$folder"
    cd "$folder/bzip2-1.0.8"
    local cflags=(-O2 -fPIC -fstack-protector-strong -D_FORTIFY_SOURCE=2 -D_FILE_OFFSET_BITS=64 -ffile-prefix-map="$PWD"=/usr/src/bzip2-1.0.8)
    local objects=()
    local src
    for src in blocksort huffman crctable randtable compress decompress bzlib; do
        gcc "${cflags[@]}" -c "$src.c" -o "$src.o"
        objects+=("$src.o")
    done
    ar crD libbz2.a "${objects[@]}"
    gcc -shared -Wl,-z,relro,-z,now,-soname,libbz2.so.1.0 -o libbz2.so.1.0.8 "${objects[@]}"
    ln -s libbz2.so.1.0.8 libbz2.so.1.0
    gcc "${cflags[@]}" -Wl,-z,relro,-z,now -o bzip2 bzip2.c ./libbz2.so.1.0.8
    gcc "${cflags[@]}" -Wl,-z,relro,-z,now -o bzip2recover bzip2recover.c
    export LD_LIBRARY_PATH="$PWD"
    for n in 1 2 3; do
        ./bzip2 "-$n" < "sample$n.ref" > "sample$n.rb2"
        cmp "sample$n.bz2" "sample$n.rb2"
        ./bzip2 -d < "sample$n.bz2" > "sample$n.tst"
        cmp "sample$n.ref" "sample$n.tst"
    done
    echo BZIP2_SIX_COMPARISONS_PASS
    readelf -d libbz2.so.1.0.8 | grep '(SONAME)'
    readelf -d bzip2 | grep '(NEEDED)'
    ldd ./bzip2
    local stage="$folder/stage"
    install -d "$stage/usr/bin" "$stage/usr/lib" "$stage/usr/include" "$stage/usr/share/licenses/bzip2" "$stage/usr/share/man/man1"
    install -m755 bzip2 bzip2recover bzgrep bzmore bzdiff "$stage/usr/bin/"
    install -m755 libbz2.so.1.0.8 "$stage/usr/lib/"
    install -m644 libbz2.a "$stage/usr/lib/"
    install -m644 bzlib.h "$stage/usr/include/"
    install -m644 LICENSE "$stage/usr/share/licenses/bzip2/"
    install -m644 bzip2.1 bzgrep.1 bzmore.1 bzdiff.1 "$stage/usr/share/man/man1/"
    (cd "$stage/usr/bin"; ln -s bzip2 bunzip2; ln -s bzip2 bzcat; ln -s bzgrep bzegrep; ln -s bzgrep bzfgrep; ln -s bzmore bzless; ln -s bzdiff bzcmp)
    (cd "$stage/usr/lib"; ln -s libbz2.so.1.0.8 libbz2.so.1.0; ln -s libbz2.so.1.0.8 libbz2.so; ln -s libbz2.so.1.0.8 libbz2.so.1)
    install -d "$stage/usr/lib/pkgconfig"
    cat > "$stage/usr/lib/pkgconfig/bzip2.pc" <<'PC'
prefix=/usr
libdir=${prefix}/lib
includedir=${prefix}/include
Name: bzip2
Description: Block-sorting compression library
Version: 1.0.8
Libs: -L${libdir} -lbz2
Cflags: -I${includedir}
PC
    for page in bzip2 bzgrep bzmore bzdiff; do
        gzip -n -c "$stage/usr/share/man/man1/$page.1" > "$stage/usr/share/man/man1/$page.1.gz"
        chmod 644 "$stage/usr/share/man/man1/$page.1.gz"
    done
    (cd "$stage/usr/share/man/man1"; ln -s bzip2.1.gz bunzip2.1.gz; ln -s bzip2.1.gz bzcat.1.gz; ln -s bzip2.1.gz bzip2recover.1.gz)
    nm -D --defined-only --with-symbol-versions /usr/lib/libbz2.so.1.0 | awk 'NF>=3{print $3}' | sort -u > "$folder/old-symbols"
    nm -D --defined-only --with-symbol-versions "$stage/usr/lib/libbz2.so.1.0" | awk 'NF>=3{print $3}' | sort -u > "$folder/new-symbols"
    printf 'ULTRA_BZIP2_SYMBOL_COUNTS old=%s new=%s missing=%s\n' "$(wc -l < "$folder/old-symbols")" "$(wc -l < "$folder/new-symbols")" "$(comm -23 "$folder/old-symbols" "$folder/new-symbols" | wc -l)"
    comm -23 "$folder/old-symbols" "$folder/new-symbols"
    # Reproducible payload archive, no host paths or owner identities.
    tar --sort=name --mtime="@${SOURCE_DATE_EPOCH}" --owner=0 --group=0 --numeric-owner --format=ustar -cf "$folder/payload.tar" -C "$stage" usr
    unset LD_LIBRARY_PATH
    cd /tmp/ultra-upstream
}
test "$(id -u)" = 1000
gcc --version | head -1
build_one /tmp/ultra-upstream/first
build_one /tmp/ultra-upstream/second
cmp /tmp/ultra-upstream/first/payload.tar /tmp/ultra-upstream/second/payload.tar
sha256sum /tmp/ultra-upstream/first/payload.tar
echo ULTRA_UPSTREAM_BZIP2_BUILD_PASS
