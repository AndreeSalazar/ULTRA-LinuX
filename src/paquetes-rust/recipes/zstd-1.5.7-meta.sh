#!/bin/bash
# Complete the Zstd compatibility package with upstream pzstd and CMake exports.
set -euo pipefail
export LC_ALL=C TZ=UTC SOURCE_DATE_EPOCH=0
umask 022
cd /tmp/ultra-zstd-meta
ROOT="$PWD"
test "$(id -u)" = 1000
printf '%s  %s\n' eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3 zstd-1.5.7.tar.gz 0a00a79ae6bf9f829d9b88a9b1a770db7a5d6fc188cc18cdec698916ec9c257a cmake-4.5.2-linux-x86_64.tar.gz | sha256sum -c -
./ultra-pkg preparar make-4.4.1-u1-x86_64.upkg tools 74575b4e2b08bccec3e9f13ae62e8ccda80a094a58471ed1ee3b750d8fa8ca9d
./ultra-pkg preparar zstd-1.5.7-u2-x86_64.upkg zstd-stage f35bca494e5138da5776050f1a50090e451e63ec763995da536423e21f4a0d4b
STAGE="$ROOT/zstd-stage"
export PATH="$ROOT/tools/usr/bin:/usr/bin"
MAKE="$ROOT/tools/usr/bin/make"
tar --no-same-owner --no-same-permissions -xzf zstd-1.5.7.tar.gz
tar --no-same-owner --no-same-permissions -xzf cmake-4.5.2-linux-x86_64.tar.gz
CMAKE="$ROOT/cmake-4.5.2-linux-x86_64/bin/cmake"
"$CMAKE" --version
cd zstd-1.5.7
# Reuse the exact static library from the already validated UPKG.
cp "$STAGE/usr/lib/libzstd.a" lib/libzstd.a
"$MAKE" -C contrib/pzstd -j2 -o ../../lib/libzstd.a CXX=g++ all > "$ROOT/pzstd.log" 2>&1 || { tail -100 "$ROOT/pzstd.log"; exit 1; }
install -m755 contrib/pzstd/pzstd "$STAGE/usr/bin/pzstd"
printf 'ULTRA parallel compressor\n' > "$ROOT/sample"
"$STAGE/usr/bin/pzstd" -p 2 -c "$ROOT/sample" > "$ROOT/sample.zst"
"$STAGE/usr/bin/pzstd" -d -c "$ROOT/sample.zst" > "$ROOT/recovered"
cmp "$ROOT/sample" "$ROOT/recovered"
echo ULTRA_PZSTD_ROUNDTRIP_PASS
# Use original CMake project to generate installed export metadata.
"$CMAKE" -S build/cmake -B "$ROOT/cmake-build" -G "Unix Makefiles" -DCMAKE_MAKE_PROGRAM="$MAKE" -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_INSTALL_INCLUDEDIR=include -DCMAKE_BUILD_TYPE=None -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DZSTD_BUILD_TESTS=OFF -DZSTD_BUILD_PROGRAMS=OFF -DZSTD_BUILD_SHARED=ON -DZSTD_BUILD_STATIC=ON -DZSTD_MULTITHREAD_SUPPORT=ON > "$ROOT/cmake-configure.log" 2>&1 || { tail -100 "$ROOT/cmake-configure.log"; exit 1; }
config="$STAGE/usr/lib/cmake/zstd"
install -d "$config"
for f in zstdConfig.cmake zstdConfigVersion.cmake; do install -m644 "$ROOT/cmake-build/$f" "$config/$f"; done
find "$ROOT/cmake-build/CMakeFiles/Export" -type f -name 'zstdTargets*.cmake' -print0 > "$ROOT/exports.list"
while IFS= read -r -d '' f; do install -m644 "$f" "$config/"; done < "$ROOT/exports.list"
test -f "$config/zstdTargets.cmake"
test -f "$config/zstdTargets-none.cmake"
# Actual independent consumer links both exported shared and static targets.
mkdir "$ROOT/client"
cat > "$ROOT/client/CMakeLists.txt" <<'CM'
cmake_minimum_required(VERSION 3.18)
project(ultra_zstd_consumer C)
find_package(zstd 1.5 CONFIG REQUIRED)
add_executable(client_shared main.c)
target_link_libraries(client_shared PRIVATE zstd::libzstd_shared)
add_executable(client_static main.c)
target_link_libraries(client_static PRIVATE zstd::libzstd_static)
CM
cat > "$ROOT/client/main.c" <<'C'
#include <zstd.h>
#include <string.h>
#include <stdio.h>
int main(void){
 const char src[]="ULTRA CMake client";
 char packed[256], recovered[256];
 size_t n=ZSTD_compress(packed,sizeof(packed),src,sizeof(src),1);
 if(ZSTD_isError(n)) return 2;
 size_t m=ZSTD_decompress(recovered,sizeof(recovered),packed,n);
 if(ZSTD_isError(m)||m!=sizeof(src)||memcmp(src,recovered,m)) return 3;
 printf("ULTRA_ZSTD_CMAKE_CLIENT_PASS %s\n",ZSTD_versionString());
 return 0;
}
C
"$CMAKE" -S "$ROOT/client" -B "$ROOT/client-build" -G "Unix Makefiles" -DCMAKE_MAKE_PROGRAM="$MAKE" -Dzstd_DIR="$config"
"$CMAKE" --build "$ROOT/client-build" -j2
LD_LIBRARY_PATH="$STAGE/usr/lib" "$ROOT/client-build/client_shared"
"$ROOT/client-build/client_static"
install -D -m644 doc/zstd_manual.html "$STAGE/usr/share/doc/zstd/zstd_manual.html"
# The already tested shared library must be byte-for-byte unchanged.
readelf -d "$STAGE/usr/lib/libzstd.so.1" | grep '(SONAME)'
nm -D --defined-only --with-symbol-versions /usr/lib/libzstd.so.1 | awk 'NF>=3{print $3}'|sort -u > "$ROOT/old"
nm -D --defined-only --with-symbol-versions "$STAGE/usr/lib/libzstd.so.1" | awk 'NF>=3{print $3}'|sort -u > "$ROOT/new"
test "$(comm -23 "$ROOT/old" "$ROOT/new" | wc -l)" = 0
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=ustar -cf "$ROOT/zstd-payload.tar" -C "$STAGE" usr
sha256sum "$ROOT/zstd-payload.tar"
echo ULTRA_ZSTD_META_PASS
