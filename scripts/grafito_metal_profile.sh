#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-only
# Outer ULTRA console. A separate test profile, no permanent boot changes.
set -eu
[ "$(id -u)" = 0 ] && [ -t 0 ] && [ -t 1 ] || { echo 'Ejecutar desde la consola principal ULTRA (no terminal grafica).'; exit 2; }
for f in /proc/[0-9]*/comm; do
    IFS= read -r name < "$f" 2>/dev/null || continue
    case "$name" in Hyprland|start-hyprland|cage) echo "Sesion grafica activa: $name. Sal normalmente primero."; exit 2;; esac
done
echo 'GRAFITO METAL 0.32 | Sesion independiente de Hyprland'
echo 'Cage temporal supervisa la pantalla; Grafito es cliente Vulkan WSI. Tres cuadros y retorno en 10s.'
echo 'No se reemplaza ni se borra Hyprland. No se instala un EFI artificial.'
exec ultra-escritorio --nvidia -- /usr/bin/python3 /windows/Users/Salazar/Grafito-METAL/present.py
