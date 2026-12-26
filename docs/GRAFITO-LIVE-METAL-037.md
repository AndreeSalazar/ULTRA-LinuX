# Grafito 0.37 — Directo e interactivo (LAB)
- 0.36 confirmado en RTX 3060 física: scanout directo 1920x1080 y restauración.
- 0.37 conserva dos imágenes Vulkan exportables, un dispositivo, dos pipelines reutilizados y alterna framebuffer con commit atómico bloqueante. Solo redibuja con cambios; no lee píxeles de vuelta a CPU.
- Teclado y ratón relativos mediante libseat, sesión UID/GID 1000, capacidades cero, NNP. Entrada acotada, sin grabar teclas; escape/timeout restauran la consola.
- Super+1..9 cambia espacio; Super+Espacio alterna panel, el ratón controla espacio y panel de muestra. No hay lanzamiento de aplicaciones reales en esta etapa. Los controles de audio/red/brillo son LAB.
- QEMU: 8 swaps con buffers KMS dumb distintos, restauración exacta, SIGTERM, liberación de seatd. No valida el DMA-BUF de NVIDIA.
- Mesa software: 32/32 (31 normales + 1 GPU), rerender misma imagen/pipeline/caché, 1.017.922 píxeles modificados.
- Metal: ejecutar solo desde consola exterior: sh /bmo/ULTRA/GRAFITO/live.sh. Escape o retorno automático a los 60 s. Hyprland/EFI/imagen base intactos.
- Siguiente: acoplar el servidor Wayland real (xdg-shell, wl_shm primero y DMA-BUF después), hit testing y foco de aplicaciones, gestión de procesos, no simular ventanas.
