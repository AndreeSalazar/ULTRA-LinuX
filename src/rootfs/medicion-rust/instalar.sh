#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-medicion-tests"
"$art/ultra-medicion-tests" > "$art/ultra-medicion.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-medir-sesion-rust"
sudo install -D -m 0755 "$art/ultra-medir-sesion-rust" "$sistema/usr/local/libexec/ultra-medir-sesion-rust"
sha256sum "$art/ultra-medir-sesion-rust" "$here/main.rs" >> "$art/ultra-medicion.log"
