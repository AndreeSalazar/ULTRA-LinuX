#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-portapapeles-vigilar"
sudo install -m 0755 "$art/ultra-portapapeles-vigilar" "$sistema/usr/local/bin/ultra-portapapeles-vigilar"
sha256sum "$art/ultra-portapapeles-vigilar" "$here/main.rs" > "$art/portapapeles-rust.log"
