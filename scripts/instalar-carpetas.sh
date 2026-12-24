#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# ULTRA Carpetas (Rust + egui + wgpu: Vulkan). Se compila aqui desde src/apps/ultra-carpetas,
# con Cargo.lock y Rust 1.97.0 fijados. Antes se prueba el nucleo (src/apps/carpetas-nucleo) y se
# comprueba que sigue siendo no_std compilandolo para x86_64-unknown-none, como BMO-X.
# Si falla, se detiene la entrega: nunca publicar el binario viejo como actualizado.
set -euo pipefail
sistema=$1; art=$2; base=$3
lab=$(cd -- "$(dirname -- "$0")" && pwd)
fuente="$lab/../src/apps/ultra-carpetas"
nucleo="$lab/../src/apps/carpetas-nucleo"
destino="${ULTRA_BUILD_CACHE:-$base}/carpetas-target"
# Never silently build an old vendored graph. The imported source is local-only.
python3 "$base/scripts/importar-super-grafo.py" --verificar || { echo 'ROJO [CARPETAS]: falta importar SUPER GRAFO vigente'; exit 1; }
command -v cargo > /dev/null || sudo pacman -S --needed --noconfirm rustup > "$art/carpetas-herramientas.log" 2>&1 ||
    { echo 'ROJO [CARPETAS]: sin Rust; entrega detenida'; exit 1; }
if ! (cd "$nucleo" && CARGO_TARGET_DIR="$destino-nucleo" cargo test --locked &&
       CARGO_TARGET_DIR="$destino-nucleo" cargo build --release --locked --target x86_64-unknown-none) > "$art/carpetas-nucleo.log" 2>&1; then
    tail -20 "$art/carpetas-nucleo.log"; echo 'ROJO [CARPETAS]: el nucleo no pasa sus pruebas o ya no es no_std'; exit 1
fi
if ! (cd "$fuente" && CARGO_TARGET_DIR="$destino" cargo build --release --locked) > "$art/carpetas-compilar.log" 2>&1; then
    tail -20 "$art/carpetas-compilar.log"; echo 'ROJO [CARPETAS]: no compilo; entrega detenida'; exit 1
fi
(cd "$fuente" && CARGO_TARGET_DIR="$destino" cargo test --release --locked) > "$art/carpetas-pruebas.log" 2>&1 ||
    { tail -20 "$art/carpetas-pruebas.log"; echo 'ROJO [CARPETAS]: fallan las pruebas'; exit 1; }
sudo install -m 0755 "$destino/release/ultra-carpetas" "$sistema/usr/local/bin/ultra-carpetas"
sudo install -m 0755 "$destino/release/ultra-entrada-ui" "$sistema/usr/local/bin/ultra-entrada-ui"
sudo install -m 0755 "$destino/release/ultra-portapapeles-ui" "$sistema/usr/local/bin/ultra-portapapeles-ui"
sudo chroot "$sistema" /usr/bin/ldd /usr/local/bin/ultra-entrada-ui > "$art/entrada-bibliotecas.txt"
! grep -q 'not found' "$art/entrada-bibliotecas.txt" || { echo 'ROJO [ENTRADA]: faltan bibliotecas'; exit 1; }
sudo chroot "$sistema" /usr/bin/ldd /usr/local/bin/ultra-portapapeles-ui > "$art/portapapeles-bibliotecas.txt"
! grep -q 'not found' "$art/portapapeles-bibliotecas.txt" || { echo 'ROJO [PORTAPAPELES]: faltan bibliotecas'; exit 1; }
# Review the selected real C sources before shipping the project viewer. A stale
# or missing report must not be silently labelled as the current source tree.
python3 "$base/scripts/revisar-proyecto.py" revisar > "$art/revision-proyecto.log" 2>&1 ||
    { tail -20 "$art/revision-proyecto.log"; echo 'ROJO: fuentes propias pendientes de revision'; exit 1; }
sudo python3 "$base/scripts/preparar-revision-entrega.py" "$sistema"
sudo chroot "$sistema" /usr/bin/ldd /usr/local/bin/ultra-carpetas > "$art/carpetas-bibliotecas.txt"
! grep -q 'not found' "$art/carpetas-bibliotecas.txt" || { echo 'ROJO [CARPETAS]: faltan bibliotecas en la imagen'; exit 1; }
echo "VERDE [CARPETAS]: $(sha256sum "$destino/release/ultra-carpetas" | cut -c1-16) instalado"
