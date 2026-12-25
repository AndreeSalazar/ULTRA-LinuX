#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-archivos-tests"
"$art/ultra-archivos-tests" > "$art/archivos-rust.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-archivos-motor"
sudo install -m 0755 "$art/ultra-archivos-motor" "$sistema/usr/local/bin/ultra-archivos-motor"
sha256sum "$art/ultra-archivos-motor" "$here/main.rs" >> "$art/archivos-rust.log"
