#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-ram-tests"
"$art/ultra-ram-tests" > "$art/ultra-ram.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-ram"
sudo install -m 0755 "$art/ultra-ram" "$sistema/usr/local/bin/ultra-ram"
sha256sum "$art/ultra-ram" "$here/main.rs" >> "$art/ultra-ram.log"
