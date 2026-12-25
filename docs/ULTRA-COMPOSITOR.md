# ULTRA-Compositor — rama experimental de política de ventanas

Objetivo: implementar un compositor propio en Rust inspirado funcionalmente en
Hyprland, conservando el escritorio Grafito y su compatibilidad gaming; no es
una reimplementación literal de Hyprland ni un reemplazo del kernel o de los
controladores. No se modifica el sistema arrancable ni se activa en A:.

## Contratos a conservar

La configuración de origen es `src/rootfs/desktop/hyprland.lua` (serie 0.57).
Inventario real de código: 12 auxiliares de `src/rootfs/bin` contienen
hyprctl/HYPRLAND_INSTANCE_SIGNATURE/socket2 y Waybar tiene módulos específicos.
SUPER GRAFO local, consulta impacto con hyprland.lua, ultra-iniciar-escritorio
y ultra-modo-juego, devolvió "sin enlaces conocidos" para los tres: su grafo
léxico no cubre este acoplamiento dinámico Lua/shell. Completamos el inventario
explícitamente con git grep, sin inventar enlaces del grafo.

| Integración | Contrato | Prioridad |
|---|---|---|
| hyprland.lua, atajos.tsv, AYUDA.txt | 9 escritorios, foco, mosaicos, atajos, fullscreen, flotantes | A |
| ultra-centro, ultra-escritorio-ir | navegación y activación de ventana/escritorio | A |
| ultra-entrada, ultra-sesion-control | entrada, restauración y salida segura | A |
| ultra-iniciar-escritorio | arranque de auxiliares, entorno Wayland y dock | A |
| ultra-modo-juego | estado de ventana activa/fullscreen; efectos reducidos | A |
| ultra-captura | captura con permisos y selección de región | B |
| ultra-pantallas | monitores, escala y cambios | B |
| ultra-ambiente, ultra-personalizar | tema y reglas, animaciones bajo demanda | B |
| ultra-medir-sesion, ultra-verificar-escritorio | diagnóstico y recuentos | B |
| waybar.jsonc | IPC, espacios, ventanas, dock y estados | B |

Ningún auxiliar se migra en la primera fase. Se diseña un adaptador de
compositor explícitamente seleccionado al integrar el backend.

## Fases y criterios

0. Política pura Rust: gestor de ventanas de 9 espacios, foco, fullscreen,
   flotantes, mosaico de división recursiva, límites de geometría, máximo
   256 ventanas, invalidación de frames coalescida. Sin crates externos,
   sin operaciones privilegiadas y `#![forbid(unsafe_code)]`.
1. Backend Wayland anidado sobre Smithay (display, xdg-shell, shm, seat y
   render de clientes reales dentro de una sesión aislada). No adoptar el
   renderer o la sincronización de desarrollo como producción ciegamente.
2. Abrir Alacritty y otras apps nativas; protocolo layer-shell, dock, captura,
   escritorios y atajos; adaptar IPC sin emular entradas arbitrarias de shell.
3. DRM/KMS, libseat, GBM/EGL, libinput, DMA-BUF; hardware NVIDIA actual.
   XWayland solo bajo demanda si compatibilidad y ciclo de vida lo permiten.
   Waybar, Wine/Proton y juegos deben seguir funcionando; compositor root
   prohibido. Rescate Hyprland permanece.
4. Pruebas A/B QEMU y metal: RAM por PSS (referencia Hyprland ~180 MiB;
   XWayland ~60 y Waybar ~32), CPU inactiva, GPU/VRAM y frame pacing p95/p99,
   entrada, cambio de espacios/aplicaciones, audio y Wine. No promover antes
   de equivalencia funcional. No inferir ventaja de Rust sin mediciones.

Referencias oficiales: [Smithay](https://github.com/Smithay/smithay) (MIT),
[Smallvil](https://github.com/Smithay/smithay/tree/master/smallvil), ejemplo
didáctico; [Niri](https://github.com/niri-wm/niri), implementación Rust
con xwayland-satellite y [COSMIC](https://github.com/pop-os/cosmic-comp).
Referencias son APIs/arquitectura, no una copia literal de Hyprland.

## Estado 0.1

`src/compositor-rust`: se compila de forma autónoma, cargo test y Clippy host,
`cargo run --manifest-path src/compositor-rust/Cargo.toml -- --demo`.
El demo devuelve placements de 3 ventanas 1920×1080 y un frame solicitado;
idle devuelve None. Esto solo valida la lógica, no realiza rendering, no
arranca un servidor Wayland, no constituye un compositor funcional. El
siguiente paso es el backend anidado Linux.

## Render lab 0.1: dos núcleos intercambiables

`src/compositor-rust/render-lab` es un ejecutable independiente con contrato
`Backend` que consume una lista de comandos de escena derivada de la política
de ventanas. Dos implementaciones: rasterizador CPU de referencia sin
Smithay, y Smithay 0.7.0/Pixman con feature opcional `pixman`. El núcleo de
ventanas no depende de ninguna de las dos; el backend, la escena y la política
están separados. Cargo.lock fijado. Sin root ni acceso a hardware.

El render se realizó en un entorno Linux de laboratorio distinto del PC, Rust
1.95, Smithay/Pixman reales sobre framebuffer offscreen 1280×720. Las tres
superficies son fixtures (no Alacritty ni Thunar ni aplicaciones Wayland
abiertas). La imagen producida por ambos backends es exactamente idéntica
píxel a píxel. `evidencias/compositor-rust-2026-12-25/grafito-lab-render-real.png`.
7 procesos independientes por backend, mediana de PSS/RSS leída de
/proc/self/smaps_rollup después del render/exportación y tiempo del primer
frame (incluye creación/copia del buffer, excluye exportación PPM):

| Backend | PSS MiB | RSS MiB | Tiempo ms |
|---|---:|---:|---:|
| CPU referencia | 7,85 | 8,54 | 2,84 |
| Smithay/Pixman | 4,37 | 5,06 | 7,80 |

Los datos no son consumo de un compositor completo. El CPU conserva su buffer
interno y devuelve una copia mientras Pixman produce una copia y descarta su
buffer temporal al salir de render; esa diferencia explica parte de la RAM
observada. No se comparan estas cifras con los ~180 MiB PSS de Hyprland, ni
se extrapolan a FPS. Las 6762 operaciones de dibujo de la escena incluyen
texto pixelado y superficies de prueba. Cloud sin permiso para sockets Unix:
el arranque de Xorg y socket de Wayland fueron bloqueados; se ejecutó un
render real offscreen en vez de afirmar funcionalidad de clientes. No se
alteró ningún permiso del PC ni se evitó la restricción del entorno.

Validación: 10 pruebas de política Rust, Clippy limpio; 2 pruebas del renderer
Linux con Pixman (incluye igualdad byte por byte), 1 CPU-only Linux y 1
CPU-only Windows compilado directamente sin dependencias adicionales.
Siguiente fase: compositor Wayland anidado/DRM con XWayland y clientes reales
cuando haya un entorno de pruebas adecuado. Hyprland sigue activo.
