#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-only
# Launch from ULTRA outer root console. No changes to stable profile.
set -eu
[ "$(id -u)" = 0 ] && [ -t 0 ] && [ -t 1 ] || { echo 'Vuelve a la consola principal de ULTRA'; exit 2; }
base=/bmo/ULTRA/GRAFITO
[ -x /arch/usr/bin/bash ] && [ -d /arch/tmp ] || { echo 'Arch no esta listo'; exit 2; }
tmp=$(mktemp -d /arch/tmp/grafito-seat.XXXXXX)
cleanup() {
    rm -f "$tmp/grafito-kms-lab" "$tmp/seat-supervisor.sh" "$tmp/informe.txt" "$tmp/native-editor.py"
    rmdir "$tmp"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
chmod 755 "$tmp"
cp "$base/grafito-kms-039" "$tmp/grafito-kms-lab"
cp "$base/seat-supervisor-039.sh" "$tmp/seat-supervisor.sh"
cp "$base/native-editor.py" "$tmp/native-editor.py"
chmod 755 "$tmp/grafito-kms-lab" "$tmp/seat-supervisor.sh" "$tmp/native-editor.py"
child=${tmp#/arch}
echo 'Grafito Wayland: editor GTK real, clic y teclado; Escape vuelve a consola (60s).'
rc=0
ultra-entrar /usr/bin/bash "$child/seat-supervisor.sh" "$child/grafito-kms-lab" metal > "$tmp/informe.txt" 2>&1 || rc=$?
cat "$tmp/informe.txt"
report="$base/informe-wayland-$(date +%s).txt"
cp "$tmp/informe.txt" "$report" && sync && echo "Informe: $report"
exit "$rc"
