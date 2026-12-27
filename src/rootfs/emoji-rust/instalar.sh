#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Laboratory stage only. No host fonts or current desktop modifications.
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
[[ -f $sistema/ULTRA-SISTEMA && -d $sistema/usr/local/bin && -x $sistema/usr/bin/fuzzel && -x $sistema/usr/bin/wl-copy ]]
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-emoji-tests"
"$art/ultra-emoji-tests" > "$art/ultra-emoji-tests.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort -C strip=symbols "$here/main.rs" -o "$art/ultra-emoji"
"$art/ultra-emoji" --check >> "$art/ultra-emoji-tests.log"
sudo install -m 0755 "$art/ultra-emoji" "$sistema/usr/local/bin/ultra-emoji"
sudo install -D -m 0644 "$here/LICENSE-UNICODE.txt" "$sistema/usr/share/licenses/ultra-emoji-selector/LICENSE-UNICODE.txt"
sudo install -D -m 0644 "$here/sources.json" "$sistema/usr/share/doc/ultra-emoji-selector/sources.json"
