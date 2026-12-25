#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build the Rust launcher in the laboratory, install only after its tests.
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
[[ -x "$sistema/usr/bin/alacritty" && -x "$sistema/usr/bin/foot" ]] || { echo 'ROJO [TERMINAL]: requiere Alacritty y Foot de rescate'; exit 1; }
rustc --version > "$art/terminal-rust.log"
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-terminal-tests"
"$art/ultra-terminal-tests" >> "$art/terminal-rust.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort "$here/main.rs" -o "$art/ultra-terminal"
sudo install -m 0755 "$art/ultra-terminal" "$sistema/usr/local/bin/ultra-terminal"
sudo chroot "$sistema" /usr/bin/ldd /usr/local/bin/ultra-terminal > "$art/terminal-bibliotecas.txt"
sudo chroot "$sistema" /usr/bin/ldd /usr/bin/alacritty >> "$art/terminal-bibliotecas.txt"
! grep -q 'not found' "$art/terminal-bibliotecas.txt"
sudo chroot "$sistema" /usr/bin/alacritty --version >> "$art/terminal-rust.log"
sha256sum "$art/ultra-terminal" "$here/main.rs" >> "$art/terminal-rust.log"
