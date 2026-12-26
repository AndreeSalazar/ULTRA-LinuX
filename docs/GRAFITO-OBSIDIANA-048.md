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
- AST de native-editor.py válido; aplicación del CSS GTK en sesión Linux todavía pendiente.
- No instalado: se requiere validar ELF Linux y regresión QEMU (incluido XWayland 0.47), después hardware. No se modifica el perfil 0.46 ni la recuperación.

