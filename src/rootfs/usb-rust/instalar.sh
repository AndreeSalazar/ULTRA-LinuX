#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-usb-watch-tests"
"$art/ultra-usb-watch-tests" > "$art/ultra-usb-watch.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-usb-watch"
sudo install -m 0755 "$art/ultra-usb-watch" "$sistema/usr/local/bin/ultra-usb-watch"
sha256sum "$art/ultra-usb-watch" "$here/main.rs" >> "$art/ultra-usb-watch.log"
