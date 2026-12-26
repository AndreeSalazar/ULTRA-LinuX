# Grafito diario 0.45 (candidato)

Autor: Eddi Andreé Salazar Matos. Fecha: 2026-12-26.

## Cambios
- Diálogos XDG reales asociados a su ventana padre, centrados y con foco; el padre conserva maximizado/pantalla completa, y recupera foco al cerrar el hijo.
- Familias de ventanas permanecen juntas al cambiar de espacio; se evitan ciclos y recorridos ilimitados de ancestros.
- Recorte de DMA-BUF inferior por geometría SHM superior; se mantiene el frente anterior si un productor no está listo. El conteo de importación distingue superficies de intentos de sincronización.
- Se conservan decoraciones, dock, portapapeles, filtro de credenciales y configuración de 0.44.

## Evidencia reproducible
- Rust 39 pruebas núcleo + 1 audio; Clippy sin advertencias.
- Linux Rust 1.95.0, build release locked/offline: 47 pruebas KMS correctas, 4 reservadas al banco real de clientes.
- QEMU/ULTRA: 2 vCPU, 2 GiB, snapshot, GPU virtual. Las 4 pruebas reservadas pasan (GTK Wayland real, diálogos tanto fullscreen como maximizado, dock, decoración/gestos, portapapeles sintético de 21 bytes, configuración singleton, Vulkan software). El padre queda visible, diálogo centrado, ventana ajena oculta y foco restaurado.
- 8 page flips virtuales a 74.99 FPS activos (74994 mHz), p50/p95 13 ms, restauración normal y por interrupción. No constituye benchmark de RTX o gaming.
- El primer intento rechazó correctamente el hash anterior del supervisor. Se fijó el hash nuevo sin quitar la comprobación. El informe correcto conserva la etiqueta anterior 0.44 del script; el ELF es 0.45 por hash y pruebas. La etiqueta se actualizó después, sin alterar lógica.
- [Informe QEMU](../evidencias/grafito-045-qemu-2026-12-26/report.txt) · [Pruebas KMS](../evidencias/grafito-045-qemu-2026-12-26/kms-units.log)

ELF SHA-256: e1a831cb50337ec48becedb7b1e0950a94dafdea27632ca7522b692c39804980.
Pruebas ELF SHA-256: 8b44b77e96bbbfaff562f38c66edfa4f511c023a4428c3d31d7f8ed08a4e45e2.

## Pendiente
0.44 permanece instalado en A:, no se reemplazó EFI, EROFS ni datos. 0.45 requiere despliegue de candidato separado y validación física RTX. Aún faltan XDG popups/subsurfaces completos, XWayland en la sesión nativa, Steam/Heronite y juegos; mediciones comparables de RAM, frames y latencia en metal. Hyprland sigue como rescate.
