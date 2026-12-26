# Grafito Obsidiana 0.48 — candidata visual

26 de diciembre de 2026. Base local Grafito 0.47, XWayland bajo demanda.

## Dirección de diseño

- Prisma conserva su silueta original. Obsidiana reduce el brillo especular y la ornamentación; la bienvenida sustituye el número gigante por tipografía editorial.
- Barra opaca oscura, áreas activas mediante acento discreto, dock con iconografía cromática contenida, marcos nativos más tranquilos y controles GTK coordinados.
- No cambian regiones de clic, atajos, sincronización, buffers DMA-BUF ni la frecuencia física. Los efectos continúan siendo geométricos y analíticos, sin un pase de blur adicional.
- Inspiración visual (sin importar código o dependencias): [Graphite comunidad](https://www.reddit.com/r/unixporn/comments/1hh0n64), [Noctalia](https://noctalia.dev/shell), [Caelestia](https://github.com/caelestia-dots/shell), [end-4](https://github.com/end-4/dots-hyprland), [Mica](https://learn.microsoft.com/en-us/windows/apps/design/style/mica), [COSMIC](https://system76.com/cosmic/theming).
- Siguiente evolución: panel contextual real, vista general de ventanas reales, registro de aplicaciones/dock, menús emergentes de clientes. Animación solo con eventos, modo reducción de movimiento, sin depender de otro shell.

## Verificación

- 32/32 tests del laboratorio Vulkan, incluida comprobación de contraste >= 4.5 para seis pares de colores.
- Render Vulkan real en RTX 3060 Windows, 1280×720 LAB, dos escenas (escritorio y biblioteca/panel). No son capturas de una sesión Linux y el panel de muestra no controla el PC. Las capturas se guardan en build/grafito-048-visual.
- AST de native-editor.py válido; queda inspección visual física de los controles GTK.
- ELF Linux x86-64 SHA256: 58d35cc5ffc6cd0938342f883860779a1c8565cc61aa6dc16e4dcd75e220c189. 48 pruebas KMS + 8 Wayland aprobadas; las 5 integraciones adicionales ejecutadas en ULTRA QEMU pasan, incluido XWayland de software bajo demanda con autenticación, desconexión, reinicio y limpieza, GTK, emoji, presentación Vulkan y recuperación KMS.
- Prueba QEMU: 8 flips, 75.01 FPS activos, p50/p95 13 ms, sin lectura de CPU; modo virtual, no benchmark físico.
- Perfil 0.48 instalado y activo en A:; 0.46 conservado. Hash de daily.sh coincide con daily-048.sh. EFI y datos.ext4 íntegros según SHA, metadatos EROFS iguales, Hyprland intacto; unidad Healthy. Falta probar en METAL, especialmente Steam. DRI3/GLAMOR no habilitados.
- Evidencia: [informe QEMU](../evidencias/grafito-048-qemu-2026-12-26/report.txt), [escritorio LAB](../evidencias/grafito-048-qemu-2026-12-26/empty.png), [panel LAB](../evidencias/grafito-048-qemu-2026-12-26/after.png).
- Arranque desde menú E o `sh /bmo/ULTRA/GRAFITO/daily-048.sh`. Salida Super+Shift+M; retorno a 0.46 con `sh /bmo/ULTRA/GRAFITO/daily-046.sh`.

