#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Build the Rust launcher in the laboratory, install only after its tests.
set -euo pipefail
sistema=$1; art=$2
here=$(cd -- "$(dirname -- "$0")" && pwd)
[[ -x "$sistema/usr/bin/alacritty" && ! -e "$sistema/usr/bin/foot" ]] || { echo 'ROJO [TERMINAL]: requiere Alacritty sin Foot'; exit 1; }
rustc --version > "$art/terminal-rust.log"
rustc --edition=2021 --test "$here/main.rs" -o "$art/ultra-terminal-tests"
"$art/ultra-terminal-tests" >> "$art/terminal-rust.log"
rustc --edition=2021 -C opt-level=2 -C panic=abort "$here/main.rs" -o "$art/ultra-terminal"
sudo install -m 0755 "$art/ultra-terminal" "$sistema/usr/local/bin/ultra-terminal"
# Old EFI uses the name foot when no program is specified. This is solely
# a compatibility link to Rust, not a second terminal.
if [[ -e $sistema/usr/local/bin/foot || -L $sistema/usr/local/bin/foot ]]; then
    [[ $(readlink "$sistema/usr/local/bin/foot") == ultra-terminal ]] || exit 1
else sudo ln -s ultra-terminal "$sistema/usr/local/bin/foot"
fi
sudo chroot "$sistema" /usr/bin/ldd /usr/local/bin/ultra-terminal > "$art/terminal-bibliotecas.txt"
sudo chroot "$sistema" /usr/bin/ldd /usr/bin/alacritty >> "$art/terminal-bibliotecas.txt"
! grep -q 'not found' "$art/terminal-bibliotecas.txt"
sudo chroot "$sistema" /usr/bin/alacritty --version >> "$art/terminal-rust.log"
sha256sum "$art/ultra-terminal" "$here/main.rs" >> "$art/terminal-rust.log"
