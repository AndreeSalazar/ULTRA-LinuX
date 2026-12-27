#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Test only: does not run PID 1, mount devices or issue a system power action.
set -euo pipefail
repo=$(cd -- "$(dirname -- "$0")/.." && pwd)
source "$repo/scripts/guardianes.sh"
out=$(mktemp -d)
trap 'rm -f -- "$out/probar-apagado"; rmdir -- "$out"' EXIT
ultra_revisar "$repo/src/apagado.c"
gcc "${ULTRA_WARN[@]}" "${ULTRA_PROD[@]}" "$repo/scripts/probar_apagado.c" "$repo/src/apagado.c" "$repo/src/guardian/ultra_guard.c" -o "$out/probar-apagado"
"$out/probar-apagado"
