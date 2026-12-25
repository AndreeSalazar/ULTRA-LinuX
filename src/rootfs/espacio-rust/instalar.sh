#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-espacio-tests"
"$art/ultra-espacio-tests" > "$art/espacio-rust.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-espacio-vigilar"
sudo install -m 0755 "$art/ultra-espacio-vigilar" "$sistema/usr/local/bin/ultra-espacio-vigilar"
sha256sum "$art/ultra-espacio-vigilar" "$here/main.rs" >> "$art/espacio-rust.log"
