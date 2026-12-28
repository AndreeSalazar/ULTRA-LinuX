#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Only resolve Kconfig in a new laboratory output; no kernel build/install.
set -euo pipefail
[[ $# == 3 ]] || { echo "Uso: $0 fuente_linux config_base salida_nueva"; exit 2; }
src=$(realpath -e -- "$1")
base=$(realpath -e -- "$2")
[[ -d "$src" && -f "$base" ]] || exit 2
[[ $(git -C "$src" rev-parse HEAD) == 32c52ec87d6245ee2d12ed5dd509e40062939b50 ]] || { echo 'Fuente distinta de la auditada'; exit 2; }
[[ -z $(git -C "$src" status --porcelain --untracked-files=no) ]] || { echo 'Fuente tiene modificaciones'; exit 2; }
out=$(realpath -m -- "$3")
case "$out" in /|"$src"|"$src/"*) echo 'Salida no aislada'; exit 2;; esac
[[ ! -e "$out" && ! -L "$out" ]] || { echo 'Salida ya existe'; exit 2; }
lab=$(cd -- "$(dirname -- "$0")/.." && pwd)
mkdir -- "$out"
"$src/scripts/kconfig/merge_config.sh" -m -O "$out" "$base" "$lab/config/ssd-laboratorio.config"
make -C "$src" O="$out" ARCH=x86_64 olddefconfig
python3 -B "$lab/scripts/validar_ssd_kconfig.py" "$out/.config" | tee "$out/ssd-config-gate.json"
sha256sum "$base" "$out/.config" > "$out/sha256.txt"
echo 'SSD_KCONFIG_LAB_PASS: solo configuracion resuelta; sin compilar ni instalar'
