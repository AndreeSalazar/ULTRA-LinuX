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

## Wayland headless 0.2: clientes reales y ciclo de vida

Referencia oficial inspeccionada: [Hyprland Compositor](https://github.com/hyprwm/Hyprland/blob/main/src/Compositor.cpp), [Renderer](https://github.com/hyprwm/Hyprland/blob/main/src/render/Renderer.cpp), [Aquamarine](https://wiki.hypr.land/hypr-ecosystem/dev/aquamarine/). Hyprland separa los managers de escritorio, protocolos, renderizado y backend DRM/KMS. Grafito conserva la separación, no intenta reproducir su árbol C++ ni exige Aquamarine. El código propio usa la API y ejemplos de Smithay 0.7.0 (MIT, referencia v0.7.0 commit a166cf4c94b5aedc332a65aa1dd753e8148829c3, incluyendo Smallvil). No hay código de Hyprland incorporado.

`src/compositor-rust/wayland-lab`: proceso Linux independiente en Rust,
con socket Wayland privado, globals wl_compositor/wl_shm/xdg_wm_base/wl_output,
asignación de IDs propios y colocación mediante Desktop. El renderer actual
es Pixman/Smithay detrás del contrato RenderBackend; la política continúa
sin dependencia de Wayland. Se despachan eventos con poll (timeout 50 ms
para terminar el ensayo) y solo se renderiza cuando hay cambios. Captura PPM
instrumentada: asignación y escritura por frame son propias del laboratorio,
no del futuro compositor de producción.

Prueba real en QEMU WHPX (2 vCPU, 2048 MiB, disco GPT sintético existente
snapshot, NIC restringida, UID 1000, sin tocar A: ni Hyprland).
Compilación Linux Rust 1.95.0, Smithay 0.7.0, Cargo.lock fijado. Se usó
una copia de laboratorio de la política con la misma interfaz Rect privada;
10 tests del núcleo pasaron. El binario ELF x86_64 mide 1,7 MiB,
SHA256 b3c0a93e3de161b015d205f59128708591424b316152c173fffa9dcea219e76a.
El banco usa dos procesos Python que hablan el protocolo Wayland real,
cada uno conecta, configura xdg_toplevel, pasa su propio fd de wl_shm,
adjunta buffer, recibe frame callback y destruye su ventana. Pixel test:
32000 píxeles cyan y 32000 morados exactos en el framebuffer 1280x720.
Dos map, dos unmap, tres frames para cuatro commits en 18 segundos.
PSS del servidor antes de clientes 3071 KiB (3,00 MiB), con ambos 10426
KiB (10,18 MiB); RSS 4352 y 12200 KiB respectivamente. Una ejecución,
no media ni comparación de escritorio completo. Incluye exportación
del framebuffer en el camino de render. No demuestra velocidad de GPU.

Captura y reporte: `evidencias/compositor-rust-2026-12-25/grafito-wayland-frame.png`
y `grafito-wayland-report.txt`. El PNG contiene dos superficies de
prueba reales, no aplicaciones de escritorio completas ni boceto de UI.

Reproducción: compilar en Linux con pixman y xkbcommon dev instalados:
`cargo build --release --locked --manifest-path src/compositor-rust/wayland-lab/Cargo.toml`.
En Windows, el banco reutiliza el GPT de QEMU verificado:
`python scripts/probar_grafito_wayland_qemu.py --base build/archivos-qemu-20261225-134026/prueba-gpt.img --binary build/grafito-wayland-lab/target/release/grafito-wayland-lab`.
No instalar en A: ni arrancar sesiones reales con esta versión. Todavía
faltan teclado/ratón reales, gestión de ventanas compleja, popups,
layer-shell, portapapeles, barras, shell, renderizado EGL/DRM/KMS y DMA-BUF,
XWayland, compatibilidad NVIDIA y pruebas con terminal/navegador/juegos.

## Entrada y GTK 0.3: eventos portables y una ventana nativa

`src/compositor-rust/src/input.rs` contiene InputRouter, sin dependencias
externas ni acceso a hardware: recibe eventos de posición, tecla y botón,
limita coordenadas y códigos, rechaza duplicados y determina ventana
visible/foco. Es reutilizable en otros sistemas (incluido BMO, con su
propio adaptador de códigos); **no** es aún un driver ni el ABI de BMO.
El adaptador Wayland comprueba además el hit-test de la superficie,
encamina eventos a Smithay Seat, teclado XKB y puntero, y crea el global
data-device. No se verificó clipboard/drag & drop todavía. Falta probar
gestos, liberación al desconectar, varios monitores, atajos, foco
entre clientes y reducir asignaciones de hit-test bajo entrada intensa.

La fuente de prueba se activa explícitamente con `--probe-input`, inyecta
un clic izquierdo y tecla A a la sesión privada, nunca al escritorio host.
`gtk_probe.py` usa GTK 3 real y GDK_BACKEND=wayland. El cliente actualiza
sus propias etiquetas al recibir eventos; no se dibuja ficticiamente
el contenido desde el compositor. QEMU WHPX 2 vCPU/2GiB, GPT sintético
snapshot, sin discos físicos, UID 1000; no se tocaron A: ni Hyprland.
Se confirmó GTK_WAYLAND_DISPLAY grafito-lab, clic (135,135), tecla A,
map/unmap y 5 frames/5 commits en 18 s. Framebuffer 1280x720,
339272 píxeles del fondo y 914 del acento esperado. Captura real
`evidencias/compositor-rust-2026-12-25/grafito-gtk-input-real.png`.

| Proceso / fase (una ejecución) | PSS KiB | PSS MiB |
| --- | ---: | ---: |
| Grafito + seat, sin cliente | 4129 | 4,03 |
| Grafito con ventana GTK | 5538 | 5,41 |
| Cliente GTK3 separado | 56508 | 55,18 |

Regresión dos clientes wl_shm con la nueva versión: color exacto 32000
píxeles cada uno, 2 map/unmap, 5 frames para 4 commits; PSS 3904/4349 KiB
en esa ejecución. Variaciones respecto a 0.2 **no** constituyen prueba de
ahorro (carga, tiempo de captura y retención distintos). 14 pruebas del
núcleo Rust (4 nuevas), Clippy local; binario Linux Rust 1.95 basado en
Smithay 0.7.0 y Cargo.lock fijo, SHA256
0e256d7dc7c391faafe668718faf9f67f13676e8e86e2c86299aca36a951c149.
Prueba reproducible: añadir `--gtk` y usar binario nuevo en
`scripts/probar_grafito_wayland_qemu.py`. Reportes GTK y regresión en
evidencias. Siguiente fase: seat con eventos reales de backend anidado,
entrada/atajos y dos apps completas, luego render EGL/DRM, layer-shell,
XWayland y pruebas gaming. Sin activación del nuevo compositor.

## Optimización 0.4: caché de mosaico y render parcial

InputRouter conserva `route` como referencia (recalcula placements) y
`route_cached` como ruta rápida (slice de geometrías actualizada en reflow,
foco actual por separado). Sin asignación de Vec ni recálculo del mosaico
en cada evento de entrada. La equivalencia se probó con 3000 movimientos
y cambios de workspace. Benchmark reproducible
`cargo run --release --manifest-path src/compositor-rust/Cargo.toml --example input_benchmark`
en Linux Rust 1.95, 8 ventanas, 500000 eventos, 7 rondas alternando orden,
black_box y mismo checksum 966159; mediana 36,125 ms frente a 4,165 ms
(8,67x). Solo cómputo de ruta, no latencia física de entrada.

Pixman conserva un framebuffer de 1280x720 (age=1 tras primer render);
OutputDamageTracker redibuja solo regiones cambiadas y devuelve área.
Captura opcional mediante archivo de solicitud explícito en laboratorio:
`--capture-on-request` realiza una copia completa solo a demanda, no cada
frame. RenderBackend sigue separado de policy. QEMU GTK: 5 draws,
3.655.000 píxeles de daño acumulado vs 4.608.000 si cinco frames completos
(20,68% menos área), actualización tecla 28.300 vs 921.600 (96,93% menos).
Una única captura completa frente a cinco de instrumentación anterior;
PNG SHA256 5cd0690023a96a9cedabd2c43a388c18c75607143449723dfe2816d355651601
idéntico byte a byte al GTK anterior; clic y A verificados.
Regresión dos SHM: 5 draws, 1.113.600 píxeles acumulados, 2 map/unmap,
32000 píxeles por color, una captura. QEMU PSS GTK compositor 4009 KiB
reposo, 7371 KiB activo (retiene framebuffer, mayor que 0.3 en esta muestra);
cliente 58082 KiB. No afirmar menor RAM ni FPS por esta optimización.
15 pruebas Rust, evidencia bench y reportes en evidencias. Binario Linux
SHA256 cc6bbc593e94776908c72119623e66d1d5ef95bc8fa7a46543ed542c9ec3394a.
No cambios A: o Hyprland. Siguiente: latencia evento->cliente->commit->render
con reloj monotónico y pruebas de salida real para input-to-photon.

## Medición de latencia 0.5: evento a framebuffer

Modo explícito `--latency-probe` (requiere --probe-input y
--capture-on-request), 24 teclas synthetic A, una pendiente a la vez.
El compositor marca CLOCK_MONOTONIC al inyectar el evento y cuando
termina Pixman/sync; GTK marca su recepción y GDK FrameClock
`before-paint`. Se exige correlación 1:1 de secuencia, orden monotónico,
commit posterior y daño no vacío. El estado visible final de la app
dice muestra 24 de 24. No se confunde before-paint con presentación
en monitor. No se capturan teclas de sesión real ni datos personales.

3 arranques QEMU WHPX independientes, 2 vCPU/2GiB, mismo GPT snapshot,
UID1000, una app GTK, captura al final (excluida de los intervalos).
Los 72 eventos (24 por arranque) se correlacionaron. Nearest-rank P95/P99
(P99 con 72 muestras es el máximo), tiempos en ms:

| Tramo | Mediana | P95 | P99 |
| --- | ---: | ---: | ---: |
| Entrada sintética a recepción GTK | 0,386 | 0,494 | 0,585 |
| Recepción GTK a before-paint | 0,397 | 0,728 | 2,369 |
| Before-paint a render Pixman | 2,723 | 9,442 | 10,195 |
| Entrada a framebuffer renderizado | 3,529 | 10,251 | 12,199 |

Mínimo total 3,245 ms, máximo 12,199 ms. Medianas por ejecución:
3,502 / 3,665 / 3,458 ms. No sumar percentiles ni equiparar con
input-to-photon, FPS, GPU, pantalla o juego. Punto a mejorar: tramo
pintado de aplicación -> commit -> render en cola, con mediciones
separadas de commit y tiempo de raster; antes de comparar con
Hyprland usar misma carga, resolución, backend y hardware, medir
presentación DRM/KMS. A: y Hyprland intactos.

Primer intento usó callback Cairo no disponible en el invitado,
descartado; corregido a GDK before-paint. Evidencia:
`evidencias/compositor-rust-2026-12-25/grafito-latency-72.json`,
tres registros raw correspondientes y captura real final
`grafito-latency-24.png` (las tres capturas idénticas SHA256
131df88d35a7a145b517234641a22830ad467dcd951794adfb8395085297b822).
Binario ELF SHA256 3cd4c0f3e84da6336a54ca251acd8f2421da956b224cb1d5cb8f3522e53e4479.
Reproducir con `scripts/probar_grafito_wayland_qemu.py --latency`
y rutas base/binario verificadas del banco.

## Control de escritorio y audio 0.6

`src/compositor-rust/src/controls.rs`: contratos independientes de OS
para atajos (modificadores, press/release consumidos sin filtrar la tecla
del atajo al cliente), ventanas y audio. 20 tests del core, 1 del CLI
y Clippy. BMO puede reutilizar la política con adaptador de sus propios
códigos y dispositivos, sin importar PipeWire ni Wayland.

Atajos: Super+1..9 cambio de escritorio; Super+Shift+1..9 mueve activa;
Alt+Tab/Alt+Shift+Tab cicla foco; Super+F11 pantalla completa;
Alt+F4 solicita cierre xdg, no mata proceso; teclas multimedia sube/baja
y mute. Super+A de momento solo emite solicitud de abrir panel,
no abre todavía una UI. Adaptador Wayland reflow remueve de Space a las
ventanas ocultas, conserva objetos clientes y reconfigura fullscreen.
Ensayo QEMU dos clientes wl_shm: ocho secuencias de atajos, cambio
1→2→1, visible 1/0/2, fullscreen sí/no, ciclo y cierre solicitado,
ambos buffers 32000 píxeles exactos al final. 2 map/unmap, captura
única; no apps físicas. Ver `grafito-controls-window-report.txt`.

Audio: contrato AudioBackend y CLI Rust `grafito-audio` one-shot,
sin daemon dedicado, argumentos cerrados y timeout de wpctl, verificación
de lectura tras cambio, sin shell. Integración multimedia Wayland
con cola 16 (try_send) y trabajador separado; no se bloquea el
hilo de entrada esperando el mezclador. Volumen base hasta 150%
por teclas normales, amplificación explícita 125/150/200/300/400/500%.
Una vez >150% por elección explícita, ajustes en rango hasta 500%;
cuando se baja a <=150% recupera el límite conservador.
Cambiar ganancia no desmutea implícitamente. 500% es control de
amplificación de software, no 5x potencia acústica garantizada;
puede introducir clipping. No se reproduce señal ni se cambia
dispositivo físico. Referencia [wpctl oficial](https://pipewire.pages.freedesktop.org/wireplumber/man/wpctl.html).

Banco QEMU aislado UID1000, PipeWire + pipewire-pulse + WirePlumber y
`module-null-sink grafito_test`. Los dos intentos por default sink
fallaron en este entorno sin system bus/metadata; variante de
prueba `--test-sink` valida media.class Audio/Sink y nombre grafito_test,
no apunta a cualquier nodo. CLI de sesión normal usa @DEFAULT_AUDIO_SINK@
y queda por probar en sesión física. Salida virtual real:
100→500→495→mute→150 conservando mute, subir no excede 150,
501 rechazado, desmute y vuelta 100. El compositor en el mismo
banco recibió tres teclas multimedia y el trabajador confirmó
105→100→mute=true. QEMU sin RTKit, no mide audio audible, DX
ni latencia de sonido; no entran drivers físicos. Comando de prueba:
`scripts/probar_grafito_wayland_qemu.py --windows --audio build/grafito-controls-lab-v2/target/release/grafito-audio`
y ruta base/binario existente verificados. Reporte integrado
`grafito-controls-audio-report.txt`.

Regresión GTK: 24 eventos normales en dos arranques nuevos, ambos
correlacionados; mediana 5,368 y 5,229 ms, P95 15,241 y 9,985 ms;
control intercalado con binario anterior en condiciones actuales
4,969 ms P95 17,529. Los 72 eventos de 0.5 daban 3,529 ms mediana
y 10,251 P95. El entorno actual también ralentizó al binario viejo;
no demuestra regresión atribuible ni ganancia. Repetir A/B alternando orden
en hardware y carga iguales. JSON de cada ensayo preservado.
Binarios Linux Rust 1.95: grafito-audio SHA256
0664735c7cce1fbc4f9796152d8fe5b8ce74e0afdbaf67241a5fb03678c26231,
Wayland SHA256 35d30ad06761ba9f370828da7a10079fcfeb675f38f1ab0a3e5505fef061802f.
A: y Hyprland intactos. Siguiente: panel audio real, mezcla por aplicación,
limitador DSP/filtros existentes, dispositivos y eventos físicos;
backend EGL/DRM, layer-shell y XWayland sin sustituir Hyprland todavía.

## Capa visual 0.7: shell y paneles reales de laboratorio

Se incorpora wlr-layer-shell de Smithay (cap 8 superficies), mapeo
y destrucción de capas, zona exclusiva para barra/dock y callbacks
de frame. Referencia [GtkLayerShell](https://github.com/wmww/gtk-layer-shell/blob/master/examples/simple-example.py).
La política de mosaico usa área no exclusiva acotada al output.
El estado y control del shell son opcionales: `--shell-status`
exporta JSON local atómico y socket Unix datagrama en runtime
privado (modo sin acceso ajeno). Único comando:
`workspace:1` ... `workspace:9`, hasta 16 datagramas/ciclo; no
expansión shell ni comandos arbitrarios. El prototipo no es una
API de producción; faltan recuperación del socket al reiniciar,
gestión de varios monitores, fullscreen con capa oculta, popups,
atajos reales de hardware, portal y control de sesión.

`desktop_lab.py` es interfaz de laboratorio GTK3, no una captura
ficticia. Tres procesos clientes independientes: shell (barra
superior exclusiva 48px y dock inferior 50px, 9 selectores,
RAM/hora), Cabina (MemTotal-MemAvailable de invitado, estado
de workspace) y Sonido (lee y usa CLI Rust grafito-audio por
subproceso acotado fuera del hilo GTK). No hay datos simulados
de GPU. Tema negro grafito, acento cyan y botones limpios.
El panel demuestra control maestro con salida virtual, no DSP
ni mezclador por aplicación. Modo --demo pulsa el botón GTK 125%
y los selectores 2/1 mediante señales del toolkit; el servidor
recibe comandos del socket y la UI refleja sus respuestas.
No fue una prueba de ratón físico. PipeWire confirmó 125% real.

QEMU WHPX 2 vCPU, 2 GiB, GPT snapshot, UID1000, audio virtual
grafito_test, no disco físico, no salida audible. Dos capas reales,
dos toplevels y tres clientes; cambio 1->2->1 y restauración de
mosaico, salida de audio confirmada. Capturas 1280x720 en
`grafito-desktop-first.png` y `grafito-desktop-optimized.png`,
reportes en la misma carpeta de evidencias. Binario Linux SHA256
e872ec026c4bcd94384743ddb9764c6b51394f66a258101a898f09dc4c89a086.

El primer render mostró 259 draws en 22s, muchos daños de widgets
pequeños debido a animaciones y actualización redundante de CSS.
Desactivamos animaciones GTK en los clientes de laboratorio,
cambios de clase solo si workspace cambia, textos solo si distintos,
progreso si delta >=1%, Cabina telemetría a 1s. Repetición 20 draws
en 22s (92,28% menos), área acumulada 10.445.120 ->7.286.940
píxeles (30,24% menos); 0 repintados durante 2s estable en
esa prueba. No equivale a medir energía o FPS. La captura
conserva disposición y respuesta de botones. PSS compositor
7524 KiB=7,35 MiB, clientes shell/Cabina/Sonido 33642/34205/34774
KiB: suma 107,56 MiB de estos cuatro procesos, PipeWire y OS aparte.
No comparar con escritorio completo de Hyprland ni con la RAM
física del usuario; Gtk/Python es una presentación experimental.
Regresión GTK sin shell: 24 teclas correlacionadas, mediana
5,491ms, P95 17,459ms; datos en `grafito-layer-latency.json`.
Una ejecución no atribuye causa ni afirma mejora de latencia.

Reproducir en el banco QEMU verificado con `--desktop --audio
build/grafito-controls-lab-v2/target/release/grafito-audio`
y el binario `build/grafito-desktop-lab/target/release/grafito-wayland-lab`.
A: y Hyprland permanecen intactos. Próxima fase: backend EGL
anidado/entrada real, UI shell nativa ligera, audio por aplicación,
DRM/KMS y XWayland, comprobar juegos y medir con la misma carga.

## 0.8 — núcleo portable sin allocator (2026-12-25)

El núcleo de Grafito usa `#![no_std]`, prohíbe unsafe y mantiene
256 ventanas y placements en almacenamiento fijo. `layout_into`
reutiliza el buffer del llamador, `route_cached` evita recomputar
el mosaico por evento y `alloc` conserva la interfaz Vec opcional.
Wayland enlaza con default-features=false. No implica que todo
Wayland, Smithay, PipeWire o el compositor sean freestanding.
Pruebas: 23 núcleo + 1 audio con alloc; 22 núcleo + 1 audio
sin alloc en Windows; 22 núcleo sin alloc en Linux; Clippy limpio.
El ejemplo nostd_smoke enlaza ELF64 x86_64-unknown-none sin
allocator, PT_INTERP ni DT_NEEDED, 4312 bytes; PIE con metadatos
dinámicos/relocaciones, entrada 0x1230. No es un arranque BMO.
El ejemplo usa una excepción acotada a no_mangle en el símbolo
ABI _start, no bloques unsafe; el núcleo conserva forbid.

Benchmark Windows, 500.000 eventos, 8 ventanas, 7 rondas
alternando orden, checksum 966159: mediana 120,852 ms API Vec,
74,675 ms buffer fijo y 8,536 ms layout cacheado. Binario anterior
118,782 y 139,982 ms en dos mediciones (cacheado 7,263 y
8,632 ms respectivamente). Mejora 1,59–1,87x en reconstrucción
del layout para esta carga; no mide latencia de pantalla ni
rendimiento de juego. Estructuras fijas Desktop 8512 B,
LayoutBuffer 8200 B, InputRouter 784 B; una capacidad fija puede
costar más memoria que un Vec para pocas ventanas.
Evidencia: grafito-nostd-benchmark.txt y grafito-nostd-elf.txt.

QEMU real del prototipo Wayland: 2 superficies layer-shell,
2 toplevels, 3 clientes, workspace 2→1 y audio virtual 125%.
21 repintados/22 s, un repintado durante 2 s de reposo, PSS
7339 KiB (7,17 MiB) del compositor; captura y reporte adjuntos.
No prueba GPU, sonido físico, input-to-photon ni BMO en metal.
La prueba desktop inicia el sink virtual al 100%; la secuencia
completa de boost permanece en --windows --audio.
Hyprland y A: intactos; siguiente paso backend EGL, DRM/KMS
y compatibilidad XWayland, después medir GPU y juegos en metal.

## 0.9 — backend EGL/GLES offscreen opcional (2026-12-25)

Grafito conserva Pixman por defecto. La feature opcional `egl`
habilita Smithay GLES, con `--egl` explícito en la sesión de prueba.
Inicialización EGL aislada en egl_backend.rs, un framebuffer
persistente, el mismo OutputDamageTracker y la misma política no_std
sin alloc. No se comparten contextos entre hilos; las llamadas unsafe
se limitan al adaptador EGL/GL documentado, no al núcleo. El dispositivo
se selecciona por render node o ruta DRM (`GRAFITO_EGL_DEVICE`).
`GRAFITO_REQUIRE_GPU=1` rechaza ausencia de nodo y nombres conocidos
de renderizado software, pero no equivale a demostrar rendimiento
de hardware. Sin selección explícita, Mesa surfaceless permite el
laboratorio CPU. No hay DRM master, KMS, salida real ni DMA-BUF
anunciado a clientes; XWayland sigue pendiente.

Linux cargo check --locked con y sin egl, ambos correctos; cargo tree
confirma que el núcleo sigue sin alloc. Prueba `--egl-smoke`:
2048 píxeles RGBA idénticos a Pixman con patrón top/bottom asimétrico;
se detectó y corrigió una inversión vertical en readback. El modo
GPU requerido rechazó llvmpipe y la ruta inexistente renderD999 también.
Reproducir:
`cargo build --release --locked --features egl --manifest-path src/compositor-rust/wayland-lab/Cargo.toml`
y ejecutar grafito-wayland-lab --egl-smoke. Los logs de nube están en
grafito-egl-smoke.txt.

Banco QEMU idéntico, 2 vCPU/2 GiB, dos superficies layer-shell,
dos ventanas, tres clientes GTK, workspace 2→1 y volumen virtual
125% confirmado. EGL llvmpipe LLVM 23.1.4: 22 repintados,
6.119.796 píxeles de daño, 142147 KiB PSS (138,82 MiB);
segunda ejecución con etiqueta correcta: 21 draws, 7.981.036
píxeles, 142559 KiB PSS (139,22 MiB). Pixman: 22 draws,
6.900.594 píxeles, 8011 KiB PSS (7,82 MiB). Capturas reales,
una por prueba. No inferir FPS ni latencia física; EGL por CPU
consume mucho más en este entorno, por eso no sustituye Pixman
por defecto. La UI de laboratorio muestra el backend seleccionado
por el banco; la ejecución EGL verifica el backend en el log.
Binario EGL/Pixman probado SHA-256:
8256ecc7c30d803257df626c008f1375c5bc540501e8d24f4308ea30701bf153.
Artefacto local build/grafito-egl-transfer/grafito-wayland-lab.
Reproducir banco existente con --desktop --audio y --egl;
omitir --egl para Pixman. A: y Hyprland intactos.
Siguiente fase XWayland, backend anidado/presentación DRM/KMS
y prueba real de RTX 3060 con GPU obligatoria.

## 0.10 — módulo XWayland (2026-12-25)

Feature opcional `xwayland`, flag de laboratorio `--xwayland`,
sin añadirla al núcleo no_std ni activarla al usar Wayland nativo.
Smithay XWM y xwayland-shell se instancian únicamente en esta ruta;
XWayland ejecuta un servidor rootless separado, sin socket abstracto.
Una ventana X11 normal pasa por la misma política de capacidad
(12 en laboratorio), layout, workspace y ciclo map/unmap que Wayland.
Compila con y sin features; cargo tree sigue mostrando núcleo sin alloc.
No se habilita puente del portapapeles ni cierre destructivo X11.
Pendientes: foco/entrada X11 real, cierre ICCCM seguro, override
redirect (menús), fullscreen de cliente, selección, DRI3/DMA-BUF,
presentación física y autenticación X11. No es un servidor de
producción: la marca GRAFITO_XWAYLAND_LAB=1 y runtime privado
son guardas de prueba, no un límite de seguridad por sí solos.
Solo en VM aislada, no usar en sesión multiusuario/metal hasta
implementar autenticación y ciclo seguro.

Primer arranque QEMU falló con SIGSEGV en libnvidia-egl-gbm
durante glamor; corrección local al hijo XWayland:
XWAYLAND_NO_GLAMOR=1 (modo de prueba shm sin DRI3) y selección
Mesa por __EGL_VENDOR_LIBRARY_FILENAMES; no altera controlador
del host ni configuración global. Referencias de parámetros:
https://man.archlinux.org/man/extra/xorg-xwayland/Xwayland.1.en
https://github.com/NVIDIA/libglvnd/blob/master/src/EGL/icd_enumeration.md

QEMU: cliente Xlib real (verde) y cliente wl_shm nativo (cian)
a la vez, 448720 y 32000 píxeles exactos de sus colores.
Cambio de workspace 1→2 (0 visibles, 2 registradas)→1 (2 visibles).
Al cerrar X11, Wayland siguió visible y finalmente se desmontó.
Pixman: 11 repintados, 6.900.000 píxeles de daño, una captura.
Compositor PSS 12252 KiB (11,96 MiB); XWayland separado 36250 KiB
(35,40 MiB); total de estos dos procesos ~47,37 MiB, excluye clientes
y OS. Cliente X11 9672 KiB, cliente Wayland 7631 KiB (muestras).
EGL llvmpipe: mismo conteo exacto de píxeles, roundtrip workspace y
unmap correcto, 9 repintados, compositor 133244 KiB PSS y
XWayland 27574 KiB. No atribuir diferencia de RAM a GPU física.
Regresión sin activar XWayland, mismo binario: GTK nativo recibió
ratón y tecla, 5 repintados, PSS 5203 KiB idle y 8726 KiB activo.
No hay XWayland en la ruta nativa. El aviso broken pipe de XWayland
aparece al terminar el compositor de laboratorio; no indica caída
durante el cliente. Se requiere probar shutdown/recuperación antes
de uso productivo. Capturas y logs grafito-x11-*.
Binario probado SHA-256 c4ae259a4e2054be081572bc5f30ea81d12c6f7f533bc8027bf10ff888f9bad6
en build/grafito-x11-transfer-v2/grafito-wayland-lab.
Reproducir cargo build --release --locked --features egl,xwayland
desde wayland-lab; banco --xwayland, opcional --egl; --gtk sin
--xwayland para regresión nativa. A: y Hyprland intactos.

## 0.11 — foco X11 e ICCCM sin cierre destructivo (2026-12-25)

El target de teclado distingue Wayland nativo y X11; usa
KeyboardTarget de Smithay para X11, de modo que se entrega tanto
el foco X11 como el evento Wayland. El puntero conserva la
ruta de superficie bajo el cursor. Al desmontar el X11 enfocado,
se limpia el foco. No se da foco del portapapeles Wayland al
servidor X11. Núcleo no_std/alloc opcional intacto.

Cierre X11: conexión local al display propio del laboratorio,
consulta WM_PROTOCOLS con un límite de 128 átomos y validación de
tipo/formato/propiedad completa; únicamente envía ClientMessage
WM_DELETE_WINDOW si está anunciado. Si no existe, rechaza.
Nunca usa X11Surface::close, XDestroyWindow ni XKillClient.
La conexión X11 síncrona todavía debe aislarse con timeout/worker
antes de producción; el runtime de prueba NO proporciona por sí
solo aislamiento X11 multiusuario. No publicar como sesión real.

Prueba real QEMU --x11-input con cliente Xlib: recibió 7 categorías
(expose, focus, pointer, buttonpress, buttonrelease, keypress,
keyrelease), botón 1 y keysym 0x61. Se pidió Close inicialmente
sin WM_DELETE_WINDOW: rechazo comprobado, cliente vivo, ventana
visible y captura de 901700 píxeles verdes. El cliente anunció
WM_DELETE posteriormente, recibió ClientMessage válido y él
mismo cerró. Final 0 ventanas. Pixman y EGL llvmpipe pasaron,
4 repintados cada uno, 3.626.700 píxeles dañados; sin afirmar GPU.
El probe invoca la acción Close de la política, no el atajo físico.
Regresión GTK Wayland sin --xwayland: clic y A confirmados, 5 draws,
PSS 5193 KiB idle/8702 activo (muestra). Regresión mixta X11/Wayland:
32000/448720 píxeles exactos, workspace 1→2→1 y unmap correcto,
12 draws, PSS compositor12300 KiB y XWayland36688 KiB. Ambos procesos
~47,84 MiB, excluyendo clientes y OS. Cargo check Linux sin/con
egl,xwayland; cargo tree confirma core sin alloc. Binario SHA-256
a2f038bf25c3e48377791d13787e6ffa476a3d17e84b2d67e5236080f2aea6d9,
build/grafito-x11-input-transfer/grafito-wayland-lab.
Evidencia grafito-x11-input-* y grafito-x11-011-*.
Siguiente: autenticación y ciclo seguro XWayland, cierre asíncrono
acotado, popups/override redirect, foco mixto bajo cambios rápidos;
salida DRM/KMS, EGL real, DMA-BUF/DRI3 y RTX física pendientes.
A: y Hyprland intactos.

## 0.12 — cierre X11 asíncrono y acotado (2026-12-25)

Un worker se crea únicamente tras iniciar XWayland. Cola máxima
4 solicitudes totales (en vuelo + pendientes), deduplicada por ID
de ventana Grafito, try_send desde el event loop; no espera a X11.
Caducidad absoluta 1000ms desde encolado, incluyendo espera en cola.
Socket UNIX no bloqueante, poll con quantum máximo 25ms para
cancelación, deadline en handshake y todas las lecturas/escrituras.
Unmap/destroy cancela el trabajo vinculado a la ventana; al salir XWM
se cancela la cola. Una petición ya enviada no se puede retirar:
si su confirmación falla, resultado DeliveryUncertain y no reintento
automático. No destruir ventana ni matar cliente; WM_DELETE_WINDOW
validado como antes. La UI recibe resultados mediante try_recv.

El worker usa exclusivamente el socket de filesystem del XWayland
propio (/tmp/.X11-unix/Xn), verifica tipo socket, UID, dispositivo e
inodo antes/después de conexión, no usa DISPLAY heredado, socket
abstracto ni TCP. Esta comprobación no es autenticación X11 y no
elimina todas las carreras de filesystem; sigue siendo laboratorio
QEMU aislado. Falta cookie por sesión, gestión segura del socket y
separar otros caminos XWM aún síncronos. No afirmar que cualquier
bloqueo del servidor X11 ya es inocuo para todo el compositor.

Cinco pruebas Linux de close_worker: socketpair real silencioso
read deadline, handshake X11 silencioso vencido en 60ms, cancelación
durante espera, cancelación después de commit conserva deadline y
cola acotada/deduplicada bajo peer detenido. Caller de laboratorio
101 ticks de 10ms durante 1019ms; 3 expiraciones y 1 cancelación,
todas las respuestas a 1000ms. El tick es del test concurrente,
no una medida de FPS ni del event loop de producción.
cargo check --locked ambos perfiles sin/con egl,xwayland, OK.

QEMU --x11-input: eventos reales ratón/teclado/foco y cierre
no destructivo igual que antes. Pixman: solicitud sin protocolo
refusada por worker en 0ms reportados, captura 901700px y cliente
visible; solicitud registrada enviada en 1ms, cliente recibe
WM_DELETE y cierra. EGL llvmpipe: ambos resultados 1ms, mismo
ciclo y pixeles. Regresión Wayland sin XWayland: clic y A, 5 draws,
PSS idle5360/activo8763 KiB. No worker en ruta Wayland nativa.
Evidencias grafito-x11-worker-*; binario local
build/grafito-x11-worker-transfer/grafito-wayland-lab SHA-256
06716692727341cb540f0a07df51816db5fc2435ec5226770c0c247742560fae.
Siguiente: Xauthority explícito y ciclo seguro, popups/override redirect,
presentación GPU real. A: y Hyprland intactos.

## 0.13 — Xauthority privada y recuperación de XWayland (2026-12-25)

XWayland de laboratorio usa display fijo :90 (falla si ocupado),
cookie aleatoria de 128 bits obtenida de getrandom y Xauthority
binario limitado a ese display. Directorio 0700, archivo 0600,
creación exclusiva, verifica propietario/tipo y no registra el
secreto. Wrapper Rust privado (symlink al propio binario) valida
argumentos de Smithay, ejecuta /usr/bin/Xwayland con -auth y
-nolisten tcp; sin socket abstracto ni cambio de DISPLAY global.
El worker ICCCM conecta mediante socket local verificado y envía
explícitamente la cookie de la propia sesión, no XAUTHORITY ajeno.
No se presenta como aislamiento contra procesos del mismo UID que
puedan leer credenciales; los clientes X11 autorizados comparten
el servidor y sigue siendo laboratorio VM. No se habilita X11
por defecto ni se altera el núcleo no_std. Sin reinicio automático.

Al desconectarse XWM, Grafito retira las ventanas X11 de la
política, cancela worker, después de dispatch deja caer el event
loop X11 y el WM, revoca la credencial, libera socket y lock,
deshabilita global XWayland y conserva event loop Wayland.
Los archivos de la sesión se eliminan por nombre exacto, sin
borrado recursivo. No confundir con aislamiento de Ring 0.

Ocho tests Linux (5 worker + 3 formato/argumentos/privacidad y
limpieza Xauthority), cargo check ambos perfiles, sin alloc.
QEMU Pixman y EGL: XOpenDisplay sin credencial rechazado,
cookie incorrecta rechazada, directorio/archivo privados,
ausencia de listener TCP en puerto 6090; cliente autorizado recibe
input, WM_DELETE seguro, cierre normal limpia credencial/socket/lock.
Mixto X11/Wayland normal (primer binario) píxeles 448720/32000,
workspace 1→2→1 y retirada X11 correcta. Sin XWayland, GTK nativo
ratón/A correcto. Binario inicial SHA
dbb34efa0ee127259e4c7d8443e3ca3115cea291b871b5558f57479d0fe20b8f.

Prueba de fallo en binario final: SIGKILL dirigido mediante pidfd
únicamente a hijo XWayland verificado de la VM, con ventana X11
y Wayland visibles. XIO error esperado en cliente X11; compositor
detecta disconnect, elimina inmediatamente credencial/socket/lock,
deja ventana Wayland visible y admite un nuevo cliente nativo
con frame callback después de la caída (ID3). 13 repintados,
17 frames, 10 commits, termina normalmente. No se reinicia Grafito
ni el sistema. Repetición final --x11-input --egl y --gtk PASS.
GTK final PSS idle5266/activo8859 KiB; no compara GPU física.
Binario final build/grafito-xauth-transfer-v2/grafito-wayland-lab
SHA b2e0206adbf230f411aeeaa821d92c990fb54df91e461fd6fcdfbfa6c6039a10.
Evidencia grafito-xauth-*. No guardar ni publicar credenciales.
Siguiente: popups/override redirect, foco mixto rápido, arranque
bajo demanda tras fallo con nueva cookie, presentación GPU real
y DMA-BUF/DRI3; pruebas físicas RTX3060. A: y Hyprland intactos.

## 0.14 - Perfil METAL EGL aislado (2026-12-25)

El lanzador de verificación scripts/grafito_metal.py reutiliza el
compositor Rust 0.13 con SHA-256 fijo (b2e0206a...6039a10).
Selecciona un nodo render PCI de NVIDIA/AMD/Intel, registra BDF,
vendor/device/driver; si hay varios exige --device explícito.
Rechaza hipervisor detectable, root, permisos ausentes y render software
(GRAFITO_REQUIRE_GPU=1). No reclama DRM master ni altera KMS, audio,
Hyprland, permisos, arranque o A:. No usa DISPLAY ni socket del escritorio.
No es todavía una sesión gráfica física ni una prueba de DMA-BUF/scanout.

Primero compara la captura de 2048 píxeles GLES/Pixman exactamente.
Luego arranca compositor EGL aislado, dos clientes reales wl_shm,
exige ambos callbacks y al menos 30000 píxeles de cada color.
Registra PSS, driver, renderer, captura PPM, logs y PASS/FAIL en un
directorio único privado en HOME. Procesos acotados, limpieza de runtime
privado; se puede ejecutar mientras Hyprland está activo. No mide FPS
ni latencia input-to-photon. El script de diagnóstico usa Python;
el compositor y el backend siguen en Rust.

Perfil portátil preparado en C:\Users\Salazar\Grafito-METAL (3 archivos).
Desde ULTRA, si Windows está montado en /windows:
    python /windows/Users/Salazar/Grafito-METAL/metal.py
Si hay varias GPU, especificar --device /dev/dri/renderD128 según salida.
No ejecutar con sudo. Enviar informe.txt; un fallo de EGL deja logs.

Self-test Windows y QEMU PASS (colores, captura truncada y vacía rechazadas).
QEMU detecta hipervisor y rechaza el perfil METAL antes de EGL; banco EGL
normal continúa con llvmpipe, 32000 píxeles por cliente, 3 draws y cierre.
Evidencia grafito-metal-preflight-qemu.txt. GPU física pendiente de arranque
en ULTRA. A: e imagen habitual sin cambios.

## 0.15 - KMS atómico de laboratorio y teclado numérico (2026-12-25)

Evidencia física 16:41 Lima (captura del usuario): RTX 3060,
PCI 0000:29:00.0 NVIDIA 0x10de:0x2504 /dev/dri/renderD128,
driver nvidia, GLES renderer NVIDIA GeForce RTX 3060/PCIe/SSE2,
smoke 364ms incluyendo arranque y readback, Wayland dos callbacks,
32000 píxeles de cada cliente, 3 draws/4 commits, RESULTADO=PASS.
PSS reposo 45709 KiB (44.64 MiB), activo 55839 KiB (54.53 MiB);
Hyprland en sesión actual 163029 KiB (159.21 MiB) según /proc/702.
Carga no equivalente; NO es una comparación completa ni FPS.

Nuevo src/compositor-rust/kms-lab (drm-rs 0.14.1 pin/lock, Rust
sin unsafe en código propio). Enumera tarjeta exacta y conectores;
exige un output, CRTC compatible y plano primario XRGB8888. La ruta
inspect es solo lectura; test-only en consola aislada solicita master,
crea buffer lineal acotado, valida atomic con TEST_ONLY/ALLOW_MODESET
y libera FB/blob/master. No cambia el modo físico. El modo vm-present
rechaza fuera de QEMU; únicamente allí aplica atomic commit, consulta
FB activo y restaura propiedades, modo y FB anterior. Primer intento
mostró scanout correcto pero rollback EINVAL al reutilizar antiguo
blob; corregido conservando un blob propio del modo anterior hasta
restaurar, y validando TEST_ONLY y CRTC tras el rollback.

QEMU virtio_gpu 2GiB snapshot, VGA virtual oculta, sin discos físicos:
26 modos, 1280x800 75Hz, test-only PASS; commit real FB activo
confirmado, QMP screendump 1280x800, cyan 64000, violet 62720,
grafito 448640/448640; recuperación del modo/FB anterior y limpieza
PASS. El patrón es un buffer lineal de diagnóstico, NO la salida aún
integrada del compositor EGL ni prueba de GPU física KMS. Dos tests
Rust Linux (pitch y límites) verdes. Binario SHA 4dbc94eb57973ee5c9aa51ecc76399414862ff375a6085d02fa1276c83b19a0d.

Core: Super+KP1..9 cambia workspace, Super+Shift+KP1..9 mueve foco,
sin Super teclado numérico llega a aplicación, Ctrl bloquea atajo.
24 tests default + 1 audio; 23 noalloc + 1 audio. Pendiente reconstruir
backend Wayland con este core; no afirmar atajos desplegados.

Próximo: conectar salida del compositor a KMS mediante GBM/DMABUF,
control de sesión/VT y restauración en metal. A:, EFI y Hyprland
intactos. No crear una entrada UEFI engañosa que arranque lo mismo;
perfil independiente solo una vez que el backend presente ventanas
reales y se pruebe rescate. Referencias: Linux DRM UAPI (TEST_ONLY)
y Smithay drm-rs.

## 0.16 - Captura Wayland presentada en pantalla KMS virtual

El puente de diagnóstico --vm-frame acepta exclusivamente PPM P6 de
1280x720, tamaño exacto. Copia una vez con pitch correcto y centra sin
escala en modo 1280x800. Rechaza dimensiones, archivos incorrectos y
ejecución física. Tres tests de buffer Linux, incluidos centrado y
padding. No es un camino de render en tiempo real: aún requiere
transferencia GBM/DMABUF y page flips; no usar copia de PPM en producción.

QEMU --wayland-frame: dos clientes Wayland reales UID1000; compositor
Pixman ejecuta 3 draws, 4 commits, 1 captura. KMS utiliza virtio_gpu,
scanout framebuffer confirmado, QMP screendump 1280x800 con 32000
píxeles cian/violeta exactos. Región central del monitor virtual
idéntica byte por byte a captura PPM original por SHA256
5351b49ec928edd136717e63ee5d5c51dd2cfc6ad8fd0268bda912794f1cafeb.
Modo y FB anteriores restaurados, cleanup PASS. Binario KMS final
dddcd460f9efdb593c246c804b2d6de4e71f04f47631b18235b85f7c90f86ee9.
Evidencia grafito-kms-wayland.txt y grafito-kms-wayland-scanout.png.
Prueba EGL metal anterior permanece vigente. A y EFI no modificados.
Siguiente integración en vivo, GBM/DMABUF, control seat/VT y perfil
UEFI independiente tras validar recuperación.

## 0.17 - EGL/GBM a KMS, tres presentaciones directas

Adaptador gbm_path.rs Rust (gbm 0.18.0, drm 0.14.1, EGL 6.0.0,
glow 0.16.0 pin/lock). Contexto EGL window sobre GBM XRGB8888
RENDERING|SCANOUT; fd duplicado comparte espacio de handles DRM.
Render GLES de patrón, swap, lock front exactamente una vez,
FB desde BO, atomic TEST_ONLY y (solo QEMU) commit bloqueante.
Retiene el BO activo hasta tras el siguiente commit y restaura modo/FB
previos antes de liberar. Sin glReadPixels, mmap, PPM ni copia CPU
del frame en esta ruta; no demuestra ausencia de copias internas
del driver. glFinish y commit bloqueante son de laboratorio, no
pipeline de latencia productiva ni pageflip asíncrono.

Primera prueba virtio_gpu: EGL llvmpipe inicializó, addfb2 EINVAL.
Corrección: consulta capacidad modificadores DRM, ruta legacy solo
para un plano lineal/implícito de offset cero cuando no hay soporte
o se rechaza addfb2. No descartar modificadores tiled desconocidos.
Segunda prueba QEMU PASS: 3 FB distintos presentados, captura QMP
1280x800 con 64000 cyan +64000 violet +448000+448000 grafito,
rollback y cleanup PASS. No se afirma GPU física KMS. Modo físico
--gbm-test-only no cambia scanout, exige render no software y consola
aislada; aún no probado al metal. Binario
859a7ba8a2b56a912f36e6e9efa4a3289e2d95e0fc4cfa1a9151f384dfe52520.

Decisión Eddi 16:59: Vulkan será renderizador principal de Grafito;
mantener EGL/GLES probado como fallback y Pixman rescate. DRM/KMS y
contratos de buffer, ownership y sincronización permanecen modulares.
No prometer mejor consumo por API. Referencia Hyprland renderer GL:
https://github.com/hyprwm/Hyprland/blob/main/src/render/OpenGL.cpp.
Siguiente Vulkan ash: capacidades DMA-BUF/DRM y prueba real de
composición, importación de memoria, sincronización y salida directa.
A/EFI y Hyprland intactos.

## 0.18 - Primer renderizador Vulkan en Rust (ash)

Nuevo src/compositor-rust/vulkan-lab: ash 0.38.0, loader dinámico,
una cola gráfica, imagen RGBA8 DEVICE_LOCAL, renderpass y dos
rectángulos reales mediante comandos Vulkan, fence y barrera de
transferencia/host. Staging de lectura solo para prueba exacta; no
promoverlo a presentación productiva. RAII libera recursos en orden,
el código unsafe queda en el laboratorio, política original no_std
intacta. --probe reporta extensiones DMA-BUF, modifier, memory_fd,
semaphore_fd, DRM y PCI; --require-gpu rechaza dispositivo CPU/software
y selección ambigua. Aún no importa imágenes DMA-BUF ni presenta KMS.

Prueba real en Linux cloud con Mesa Vulkan lavapipe 25.0.7 extraído
de paquete oficial Debian, no instalado al sistema (driver software
llvmpipe 19.1.7). 921600 píxeles exactos: cian 32000, violeta 32000,
fondo grafito 857600. 61.659ms arranque dispositivo+render+readback;
no FPS ni rendimiento físico. --require-gpu rechazó llvmpipe; unit
test de píxel incorrecto/truncado PASS. Evidencia grafito-vulkan-software.txt.
Binario SHA a0bf65f0620ee62e1e751af8c091b99fd48618ff47d9fb9f4397e818bc546c8a.

Perfil portable METAL ampliado sin tocar A: C:\Users\Salazar\Grafito-METAL
contiene vulkan.py y grafito-vulkan-lab. Desde ULTRA:
    python /windows/Users/Salazar/Grafito-METAL/vulkan.py
Prueba Vulkan real en usuario normal, GPU requerida, staging privado
y tiempo acotado. Registra interop y GPU, no toma control de pantalla.
No reiniciar todavía si se sigue avanzando el backend.
Próximo integrar importación/exportación DMA-BUF y modifiers con
Vulkan y KMS, imágenes directas y fence, Wayland y control seat/VT.
Mantener EGL/GLES y Pixman como recuperación, A: intacta.

## 0.19 - Base visual Grafito Shell renderizada por Vulkan

Escena de diseño no interactiva, inspirada en la organización de
macOS, original y oscura: barra superior, 9 workspaces, dock flotante
con 7 iconos vectoriales, biblioteca, centro de control y paleta.
Inter regular/bold redistribuidas con licencia SIL OFL en assets.
Geometría de escena separada de Vulkan; fontdue rasteriza glyphs a
spans de cobertura, shader WGSL compilado a SPIR-V con Naga.
Una sola llamada vkCmdDraw con mezcla alfa explícita, 116235 vértices
y 2789640 bytes de geometría, captura 1280x720. Este coste de malla
es experimental, no representa RAM total ni latencia del escritorio.
Render real Mesa lavapipe (software, hardware=false), tiempo 94.068ms
incluye inicialización y readback, no FPS. La escena muestra KMS
por integrar, no simula telemetría física ni apps funcionales.
Regresión Vulkan smoke exacta 921600 píxeles; 2 tests Linux PASS.
Binario 630bd38fda7f7fec059b627beaafe8ff0c65c2673827a552e62f22ba84a480dd.
PNG real SHA 85d60416a53a20c3988e99b2090b1ecf48670a27c14be2b36c72c73d9d25225b.
Evidencias grafito-vulkan-desktop.png/.txt. Entrada --desktop genera
PPM nuevo en cwd, sin window system ni modificar el escritorio.
Siguiente: iterar diseño con referencias, atlas de glifos/texturas,
integración de superficies reales Wayland y Vulkan DMA-BUF/KMS.
A/EFI y Hyprland intactos.

## 0.20 - Refinamiento visual con referencias de diseño

Referencias consultadas (2026-12-25):
- Apple Dark Mode https://developer.apple.com/design/human-interface-guidelines/dark-mode
- Apple Toolbars https://developer.apple.com/design/human-interface-guidelines/toolbars
- GNOME Sidebars https://developer.gnome.org/hig/patterns/nav/sidebars.html
- GNOME Browsing https://developer.gnome.org/hig/patterns/nav/browsing.html
- KDE Icons https://develop.kde.org/hig/style/icons/
- COSMIC UX https://system76.com/cosmic/ux

Aplicado sin copiar assets externos: toolbar con retroceso/avance
y selector grid/lista, buscador claro; sidebar con iconografía
monocromática original y estado activo acentuado por color y borde,
breadcrumb, recuento de bibliotecas, superficies elevadas más
legibles, acento seleccionado con marca no solo color, dock centrado
simétrico y separado en launcher/apps/utilidades. Texto secundario
#9aa2ad contraste nominal 7.03, 6.68, 6.11, 5.60 sobre las cuatro
bases de prueba; test umbral 4.5, no declaración de accesibilidad
de toda la aplicación. Controles son todavía escena de diseño,
no acciones interactivas; prioridad siguiente hit-testing/estado
y atlas de glifos para evitar malla pesada de texto.

Vulkan real software render 1280x720, 124983 vértices / 2999592 bytes
en una llamada de dibujo, 68.513ms inicialización+readback (no FPS).
Smoke conserva píxeles exactos; tres tests PASS. Binario
9170ebc6e6398e4593455a6db71fbd7d1aaab78eff94bbf4f9fc16e44e929c94
PNG c4e9e9037be8cc5ca467c4b6ff993090ac71de28cd7271b1e75df1f6b3cb0512.
Evidencias grafito-vulkan-desktop-refined.png/.txt; A/EFI intactos.

## 0.21 - Grafito Cristal, acabado opcional

--desktop conserva mate exacto (píxel por píxel frente a 0.20).
--desktop-glass activa variante cromática, reflejo especular
procedimental, borde iluminado, luz ambiental y fondo original con
matices teal/violeta. Shader fragmento WGSL/SPIR-V usa UV compacto
R16G16_UNORM (4 bytes/vértice); sentinel mate, brillo acotado,
sin muestreo del framebuffer, blur, postes ni copia extra. No es
refracción real ni reflejo de otras ventanas. Texto permanece mate.
Una llamada de draw y 125007 vértices/3500196 bytes en Cristal,
mate 124983 vértices/3499524 bytes por formato compartido; futura
optimización de atlas y memoria. No afirmar menor carga real sin metal.

Vulkan lavapipe software 1280x720: mate exacto con 0.20,
Cristal 774673 píxeles diferentes, smoke 921600 exacto. Cuatro
tests Linux PASS incluida separación de material y stride 28.
Captura real grafito-vulkan-cristal.png, logs cristal y mate.
Binario 118be79e777dd6dfba6c763a2e25e0417d8b07cd4d64e955ed70f8402257b40b.
PNG 8bb733eed3e528c77ebcdde1c4f9ef30ae638111a1df364b7eeef8bef748ba48.
Escena estática, A/EFI intactos, KMS Vulkan pendiente.

## 0.22 - Motion Grafito: transiciones acotadas por evento

Referencias oficiales consultadas 2026-12-25:
Apple Motion https://developer.apple.com/design/human-interface-guidelines/motion
Fluent timing https://learn.microsoft.com/es-es/windows/apps/design/motion/timing-and-easing
Apple accesibilidad https://developer.apple.com/design/human-interface-guidelines/accessibility

motion.rs política pura: track armado por evento, monotónico, devuelve
frame final y luego None (sin timer ni daemon; todavía consumidor de
laboratorio). Dock pulsa 5px/160ms, Centro de Control opacidad y
traslación 12px/240ms con ease-out cúbico, reflejo por push constant
4B/320ms; movimiento reducido entrega un estado final en una sola
muestra. Sin animar de forma permanente ni exigir cambio de colores.
No se afirma integración interactiva en vivo ni 60 FPS medidos.

CLI --desktop-glass --motion-ms=0..320 [--reduced-motion] renderiza
una muestra a PPM nuevo, 21 muestras Vulkan diferentes a intervalos
nominales 60Hz, codificadas con FFmpeg H264 video silencioso 1280x720,
1.85s (320ms animación + pausas de revisión), 108108 bytes.
Regresión pixel exacta: modo Cristal estático idéntico a 0.21;
movimiento reducido t=0 idéntico al último frame normal. Seis tests
Linux verdes incluyendo 1000 ticks sin trabajo tras fin y rechazo de
ticks repetidos/retroceso; no es prueba de tiempo de GPU física.
Shader SPIR-V con push constant y escena original. Binary SHA
23916da46254ce820c26dc4116d09bd25013573c283804e2e200b39eed6a0c30;
MP4 1df0a6c922bb1bfb1d4d6d96450714b9041197ec4d97aae821dade481c4f1f3f.
Evidencias grafito-vulkan-motion.mp4/.txt. Próximo conectar eventos
reales a track, renderer reutilizable y atlas; seguir Vulkan DMA-BUF
y KMS antes de perfil UEFI. A/EFI intactos.

## 0.23 - Cristal predeterminado y portada técnica actualizada

Elección aprobada por Eddi: --desktop selecciona Cristal, --desktop-glass
alias compatible, --desktop-matte conserva el acabado sobrio.
Parser independiente del loader Vulkan con help/version, validación de
argumentos, tiempo de movimiento y modo reducido. Nueve tests Linux PASS;
capturas default Cristal, Mate explícito y movimiento reducido iguales
píxel por píxel a las referencias 0.21/0.20/0.22 respectivamente.
Binario 332432586264bfb641fb9f2823b454812fd63f7338835e31b1bc61246451a097.
Evidencia grafito-vulkan-default.txt. Las transiciones siguen siendo
muestras del laboratorio, no sesiones gráficas instaladas.

README principal reorganizado: captura real, vídeo, arquitectura,
matriz de pruebas/limitaciones, instrucciones del laboratorio, licencias
y referencias; se conserva íntegro el contenido anterior en
docs/README-HISTORICO-2026-12-25.md con enlaces relativos rebajados.
32 enlaces locales del README y 127 del histórico verificados sin faltantes.

Perfil portátil nuevo: desde ULTRA, usuario normal:
    python /windows/Users/Salazar/Grafito-METAL/escritorio.py
Opcional --mate, --movimiento-ms=160, --reducido con tiempo.
Verifica hash, GPU física, PPM y resultado; guarda captura/informe
en HOME privado. No reclama DRM master, no modifica desktop activo,
no arranca automáticamente ni sustituye Hyprland. A/EFI intactos.
La prueba física Vulkan aún pendiente. Siguiente interop KMS y
superficies/controles interactivos mediante un renderer persistente.

## 0.24 - Negociación explícita Vulkan / DMA-BUF / KMS

Antes de compartir un buffer se consulta la GPU elegida, no solo la
presencia de extensiones. `--interop-probe` enumera modificadores DRM
para XR24/XB24 (BGRA/RGBA de 8 bits, alpha ignorado en scanout) y usa
`vkGetPhysicalDeviceImageFormatProperties2` con DMA_BUF_EXT, formato,
modifier, uso de color/transferencia y memoria externa. Primera ruta
conservadora: un plano, importable y exportable, una muestra, tamaño
1920x1080 al menos; dedicado si el driver lo exige. Límites y rechazo
explícitos. Identidad PCI y/o DRM primary de la GPU seleccionada.

`grafito-kms-lab --format-modifiers /dev/dri/cardN` lee IN_FORMATS del
plano primario compatible con cada CRTC conectado y activo, sin
adquirir master explícitamente ni hacer commit. El parser acotado
valida versión, offsets, tablas, máscara de 64 bits y pares exactos.
No presume LINEAR cuando falta IN_FORMATS. `interop.py` comprueba
SHA256 de ambos ELF, identifica una única tarjeta mediante PCI y/o
major:minor, cruza pareja fourcc/modifier y extensión máxima de la
imagen con modo actual. Un candidato no prueba importación, asignación
ni presentación; falta comprobar layout, propiedad externa, fences y
Atomic TEST_ONLY con el buffer real. No modifica sesión, EFI ni A:.

Pruebas: 11 Vulkan Linux y Windows, 5 KMS Linux, 2 parser Rust
aislado en Windows, 6 comprobaciones del cruce. Render lavapipe de
921600 píxeles exactos y tema Cristal 1280x720, una llamada de dibujo.
Windows RTX 3060 y lavapipe rechazaron interoperabilidad DMA-BUF por
extensiones faltantes (Windows no es ULTRA); QEMU virtio_gpu consultó
conector pero no halló plano activo con modificadores explícitos.
No se declara que NVIDIA Linux sea incompatible sin probarla.

ELF Vulkan SHA256 1aea132444e57bfe4915d6af600bdfae1b13ca536208f3c36421dda1b2f78992
ELF KMS SHA256 3ce4b93dc08f76939beb9b23fa1d543ff167b52127a8c85b41ae080d7fd90ef4
Desde el escritorio ULTRA, sin sudo:
    python /windows/Users/Salazar/Grafito-METAL/interop.py
RESULTADO=CANDIDATOS o NO_VERIFICADO (informe en HOME).
Evidencias grafito-vulkan-interop-linux.txt y grafito-kms-modifiers-qemu.txt.

Referencias:
- https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_image_drm_format_modifier.html
- https://docs.vulkan.org/refpages/latest/refpages/source/vkGetPhysicalDeviceImageFormatProperties2.html
- https://docs.kernel.org/gpu/drm-kms.html

## 0.25 - Grafito Vivo, distribución adaptativa de ventanas

Referencias de diseño aplicadas: Apple Materials (capas y controles),
Microsoft Mica (profundidad sin desenfoque continuo), COSMIC applets y
pilas, GNOME sliders/switches y KDE iconos simbólicos.
https://developer.apple.com/design/human-interface-guidelines/materials
https://learn.microsoft.com/en-us/windows/apps/design/style/mica
https://system76.com/cosmic/ux
https://developer.gnome.org/hig/patterns/controls/sliders.html
https://develop.kde.org/hig/style/icons/

Nuevo `--shell` (también `--shell-matte`) con estado de muestra real:
panel abre/cierra, audio y brillo simulados, red y modo juego simulados,
tema Cristal/Mate, cinco acentos, movimiento reducido, dock, lanzador,
biblioteca cuadrícula/lista, vistas compactas, nueve espacios, varias
ventanas por espacio. No acciona audio real, brillo, red ni ejecutables.
No inventa telemetría: monitor muestra sin lectura. El modo juego del
LAB suprime Cristal y movimiento, sin alterar la política real.
Eventos `--click=x,y`, `--move=x,y`, `--key=...`, máximo 64; `--clock`
HH:MM opcional. `--desktop` anterior conserva hash PPM exacto.

Eddi eligió teclado numérico el 25 dic 19:11: Super+Numpad 1-9
coloca ventana por posición; 5 maximiza 1280x720, 4/6 mitades,
7/9 superiores y 1/3 inferiores, 8/2 mitad superior/inferior.
Super+1-9 fila superior cambia workspace, Super+Shift+número mueve
ventana, KP ordinario sin Super llega a aplicación; Super+F11 alterna
fullscreen en el núcleo. En la vista maximizada se esconden panel/dock,
Escape restaura. Minimizar retiene posición en el modelo de muestra.

Distribución adaptable: referencias COSMIC stacks, i3 y Dwindle/master
https://system76.com/blog/post/cosmic-de-tiling-redesign-and-libcosmic-rebasing
https://i3wm.org/docs/userguide.html
https://wiki.hypr.land/configuring/layouts/master-layout/
El núcleo no_std comparte Grid con Vulkan (dependencia Rust local).
Capacidad por tamaño utilizable, objetivo mínimo 480x280, división
equilibrada, resto de píxeles distribuido, margen de 5. En área menor
al objetivo se conserva al menos una ventana. Al saturar, pila de
overflow conserva todos los clientes y prioriza foco sin cerrar ni
mover a espaldas del usuario; contención de posiciones manuales por
máscaras 2x2, foco gana conflictos, automáticas aprovechan zona libre.
El último tile representa al cliente reciente de la pila; Alt+Tab,
dock y aviso ámbar recuperan ventanas. Estado Wayland JSON exporta
active_windows, visible y stacked; el aviso visual es del laboratorio
Vulkan. Aún no hay integración de la nueva interfaz Vulkan con las
superficies reales.

Pruebas Linux: 27 núcleo no_std, 19 Vulkan, 8 adaptador EGL/XWayland.
Windows: 28 núcleo alloc, 27 no-alloc (+1 test de audio en ambos),
19 Vulkan. Política de preview verificada con 64 argumentos acotados.
QEMU hermético: dos clientes Wayland reales, 8 atajos de ventana
anteriores preservados, [32000,32000] píxeles, GRAFITO-WINDOWS-OK.
Core y preview prueban nuevo Numpad, no se afirma que se inyectara KP
en esta regresión QEMU. Capturas Vulkan físicas RTX 3060 en Windows:
seis aplicaciones abiertas, cuatro tiles visibles y dos agrupadas
(127011 vértices/3556308 bytes, un draw), sin cerrar ventanas.
Prueba Linux vuelve pixelexacta de maximizar/restaurar, viejo Cristal
PPM exacto a 0.24. Windows también restauró el estado exacto en prueba
previa de mismo diseño. Los tiempos de inicialización/lectura no
representan FPS. Vulkan Linux físico aún pendiente.

Binario Linux portable SHA256 e0045ca7b121d3dc52f812e44e332cfb60c7fc1a54fe81c0eedb75980823de07.
Desde sesión ULTRA: `python /windows/Users/Salazar/Grafito-METAL/vivo.py --captura --demo=lleno`.
Sin --captura abre ventana GTK que muestra el readback Vulkan y admite
eventos de ratón y teclado en la ventana: números normales para
escritorio, KP para snap sin grab global, Tab para ciclo, R reinicia
el laboratorio. Re-render únicamente por interacción, un trabajador,
no daemon; usa un proceso/render por evento y copia PPM: no es el
pipeline de producción. La captura portátil se validó en lavapipe;
GUI GTK no validada en cloud porque el entorno denegó la creación
del socket Wayland privado; probar en ULTRA. No usar sudo.
A/EFI e Hyprland intactos; interoperabilidad KMS aislada.

### Grafito Vivo 0.26: gestor de ventanas y dock contextual

El menu Ventanas, el aviso de capacidad y Super+W abren un gestor
modal por espacio. Estados: foco (cian), visible (gris), agrupada
(ambar), minimizada (violeta). La lista conserva orden de creacion,
incluye minimizadas, permite recuperar una ventana sin perder su
posicion; el click fuera y Escape cierran sin atravesar la interfaz.
El dock refleja los mismos estados y muestra etiqueta al pasar el
puntero; reloj permanece visible con el aviso de saturacion. No
realiza consultas de layout por cada icono, no requiere daemon.
La ventana activa recibe un contorno y titulo discretos.

21/21 pruebas Vulkan en Windows y Linux, pruebas de recuperar con
snap, cancelacion sin click-through y aislamiento entre espacios.
RTX 3060 fisica Windows offscreen y Linux lavapipe: seis ventanas
conservadas, una minimizada, una agrupada, cuatro visibles; render
un draw. Captura en evidencias/compositor-rust-2026-12-25/grafito-vivo-gestor.png.
No equivale a un compositor Vulkan conectado a clientes reales.

Binario Linux SHA256 52e9544fc8e5d80b295b8c4569a7c5e9fd4708334ecdb462a56d4279e0ff9bb9.
Preview portable: python /windows/Users/Salazar/Grafito-METAL/vivo.py --captura --demo=gestor
Sin --captura vista GTK (W abre gestor); 0.25 queda respaldado.
KMS, A:, EFI y Hyprland no se modificaron. GUI fisica Linux pendiente.

### Grafito Vivo 0.27: transiciones especifícas por evento

Se conserva el estado previo al ultimo evento significativo (el
movimiento de cursor no lo sustituye). Interpolacion cubica de
geometria de ventanas que cambian de rectangulo/entran, intensidad
de foco y apertura del gestor. El brillo global de demostracion
no se activa en esta escena; se mantiene en --desktop anterior.
Fin a 240 ms, sin bucle ni temporizador permanente; modo reducido
y juego terminan inmediatamente. No se anima la salida de ventanas
ni existe todavia planificador Vulkan en vivo dentro de GTK.

22/22 pruebas Rust Vulkan en Windows y Linux. RTX 3060: 3 series
(maximizar, foco, gestor), 7 estados de pixel distintos por serie;
hash PPM final a 240 y 320 ms identico al estado sin transicion,
tambien al modo reducido a 0ms. Linux lavapipe: apertura intermedia
distinta y final/reducido exactos. GIF de capturas reales, no FPS.

Binario Linux SHA256 62b9678a62723c62d9642867fd900c9cfbf4426a8de9a9f942088bf480792fa2.
Prueba portable: python /windows/Users/Salazar/Grafito-METAL/vivo.py --captura --demo=gestor --motion-ms=80
La vista GTK mantiene render por evento final; no inicia animacion
en vivo con procesos por fotograma. Version 0.26 respaldada.
Sin modificar A:, EFI, Hyprland, KMS ni publicar cambios.

### Grafito Vivo 0.28: texto compacto y cache de glifos

Fusion vertical de corridas horizontales de cobertura alfa 4-bit
con identicos x, ancho y alfa, sin solapamiento. Cache acotada a 512
glifos por escena (caracter, tamano exacto, peso), reutiliza metricas
y rectangulos. Sin dependencia adicional, atlas o cambio de shader.
Test reconstruye cada pixel cuantizado de glifos y cache hit/miss.

RTX 3060 comparativa 0.27 vs 0.28:
* escritorio 125007 -> 101115 vertices (-19.11%)
* inicio 152631 -> 122361 (-19.83%)
* gestor 174759 -> 139863 (-19.97%), bytes 4893252 -> 3916164
* mitades 74043 -> 60765 (-17.93%).
* gestor movimiento 80ms: 174759 -> 139863.
Los cinco PPM son identicos SHA256, incluidos los fotogramas animados.
Gestor: 408 hits, 205 rasterizaciones; 22213 corridas -> 16397 rects.
Esto reduce geometria, no equivale a ahorro medido de RAM o FPS.
Linux lavapipe: escritorio, gestor y movimiento exactos; el escritorio
historico conserva SHA 6f492f7c562dd1a24be704cd90dcee63feb626ab4c65ea3634642541ef26e839.
23/23 tests Rust en Windows y Linux.

Binario Linux SHA256 d63fa243b58e6f623ccb06ed9d64942632dd3bc47b927ac935c1c17de036b800.
Portable vivo.py actualizado, 0.27 respaldado. Sin modificar A:, EFI,
Hyprland, KMS ni publicar cambios.

### Grafito Vivo 0.29: Vulkan retenido y canal RGB

--shell --stream: una instancia, dispositivo, pipeline, imagen,
framebuffer, pool, fence y escena retenida. Reinicio de command pool
solo tras fence; buffer vertex crece en potencia de dos hasta
300000 vertices, nunca se achica por fotograma. Reutiliza fuentes,
caches, vertices y buffer RGB. Stdin bloqueante: max 128 bytes/linea,
4096 peticiones, entradas tipadas, no paths, sin render en reposo;
evento redundante responde IDLE. --stream-pipe entrega RGB en memoria
(2764800 bytes, cabecera con id y longitud), sin archivos por frame.
Prioridad HOST_CACHED|HOST_COHERENT para lectura, fallback coherente,
copia RGBA en bloque tras fence, conversion RGB en memoria CPU.

RTX 3060 Windows: 9 cuadros iguales pixel a pixel a modo frio,
1 pipeline, 1 reserva vertex, un evento redundante, reposo 500ms
sin cuadros. 8 eventos calientes mediana envio-a-RGB 4.835ms,
max 7.695ms; escena 0.438-1.664ms (segun corrida), GPU + espera
aprox 0.84-4.1ms; no mide presentacion ni FPS. Antes de elegir memoria
cached / copiar en bloque, mediana canal 188.022ms.
47 cuadros con gestor saturado, dos reservas (131072 -> 262144),
una tuberia, 40 alternancias mediana 7.072ms, max 11.775ms.
Cero PPM en modo pipe. 26/26 pruebas Rust en Windows y Linux.
Cliente Python verificado en ambos: Linux lavapipe 21.424ms evento,
RGB exacto. Regresion escritorio SHA historico exacto 6f492f7c562dd1a24be704cd90dcee63feb626ab4c65ea3634642541ef26e839.

Lanzador GTK versionado scripts/grafito_vivo_metal.py usa un proceso,
lee paquetes en hilo, presenta GdkPixbuf desde bytes, sin disco.
Reset R reinicia proceso. GUI GTK fisica Linux no verificada aun;
--stream-test valida el mismo canal sin GUI. No es un swapchain
Wayland directo, no es scanout ni mide latencia foton-a-foton.
Linux ELF SHA256 c32a9ce4a6c4b8ba0fab4ed3fbe1b67b3d4cef2a98eb37746426b35c52a30601.
Comando: python /windows/Users/Salazar/Grafito-METAL/vivo.py --stream-test
Sin --stream-test abre visor. 0.28 respaldado, A:, EFI, KMS y
Hyprland intactos. No push.

### Grafito Vivo 0.30: animaciones interactivas reales en el stream

Protocolo animate + tick=1..240, monotono, no bucle permanente.
El cliente muestrea cada 16 ms y omite cuadros vencidos; el final
siempre es exacto a 240 ms, sin mas solicitudes. Reduced/game
aplican un solo cuadro. Minimizacion hacia icono del dock, cierre
con contraccion, fade del gestor al cerrar. Estado logico definitivo
no responde al hit test de salida. GTK usa mailbox de un cuadro
pendiente y un evento pendiente, sin acumular fotogramas.

RTX Windows: minimizar, restaurar y maximizar 16 cuadros cada uno,
244.020/244.860/244.059ms de evento a ultimo RGB, PPM final identico
al render frio, reposo sin fotogramas. 35 cuadros incl apertura/cierre
 del gestor y reduced: 1 pipeline, 2 reservas; reducido = 1 cuadro.
28/28 Rust tests ambas plataformas, Linux lavapipe cliente de
animacion PASS (omite muestras cuando GPU software tarda),
escritorio historico hash exacto. GIF capturado del stream RTX real,
no mide la presentacion en pantalla ni FPS. GUI fisica pendiente.
ELF Linux SHA256 4e643d0f542bd8d15d5579f2479cb038a13d2732f53301a0d9eb3ddb81cc08b5.
Portable vivo.py --animation-test o sin flags para GTK. 0.29 respaldo.
Sin cambios A:, EFI, KMS, Hyprland ni publicacion.

### Grafito Vivo 0.31: identidad Prisma

--shell-prisma opcion creativa, grafito negro, cinta de obsidiana
facetada con bisel iridiscente y luz suave segun workspace/foco.
Nueve colores de ambiente interpolados por evento, marca y dock
oscuro propios, espacio libre numerado. Geometria procedural por
triangulos, sin imagen, textura, blur ni shader extra. En modo
juego se dibuja solo gradiente para el fondo (6 vertices); modo
reducido no anima. --shell anterior conserva pixels exactos.

RTX real captura cinco variantes: espacio 02 44997 vertices,
03 45681, inicio 125211, terminal partido 42627. Tres cambios de
estado con hilo persistente a 16 muestras, 244.06/244.61/243.77ms
hasta ultimo RGB exacto al modo frio. Reposo sin frames. 29 tests
Rust ambos OS. Linux lavapipe cambios de espacio exactos (43
cuadros, un pipeline), escritorio historico SHA exacto. No es
una medicion de presentacion fisica ni de FPS.
Capturas: evidencias/compositor-rust-2026-12-25/grafito-prisma-empty.png,
grafito-prisma-violet.png, grafito-prisma-dashboard.png.
ELF Linux SHA256 f703acd90d42b5779bafd33472033c421375cd0771c07664c869d7b4154c2855.
Portable vivo.py predeterminado Prisma; --estilo grafito conserva
clasico. --captura --demo=espacio prueba el anillo sin GTK.
Vista fisica GTK pendiente, no cambios en A:, EFI, KMS, Hyprland, no push.

### Grafito 0.32: superficie Vulkan nativa sobre Wayland

Feature Linux wayland-present: xdg-shell y libwayland nativo,
swapchain FIFO B8G8R8A8_UNORM/R8G8B8A8_UNORM, uso TRANSFER_DST
validado; escena persistente a imagen GPU y un blit GPU al swapchain.
Semaforo de presentacion por imagen, fence, callback Wayland y
limites. No asigna buffer de readback en WSI, no usa GTK ni PPM;
no es scanout directo, ni elimina al compositor anfitrion.
--present-frames=1..8 --present-hold-ms=0..15000, escenas de prueba
acotadas, no entrada de aplicaciones reales. Win/feature ausente
rechazo explicito, 31/31 tests Windows y Linux. Desktop historico
PPM SHA exacto.

QEMU snapshot sin disco fisico: lavapipe Arch 26.2.5-1 extrajo paquete
solo en /tmp, firma GPG VALIDSIG 83BC8889351B5DEBBB68416EB8AC08600F108CDF,
huella oficial https://archlinux.org/people/developers/.
Archivo SHA e14837dfe51c29d8bdb29422b40daaafc2291908c4a6349a0e63addd09fa546b,
firma SHA 54a48ed17ffad22d4fe77fede37b235475f4292fca5ef582b7cb71d79e906578.
Compositor Grafito Wayland Pixman recibio 3 callbacks, swapchain
1270x710 5 imagenes FIFO, CPU software (hardware=false), cero
readback EN CLIENTE, 6904 pixeles del numeral 03 en captura del
compositor, desmontaje correcto. Tiempos software no FPS fisico.
ELF Linux SHA256 1e3d15d34913a81c76c9abe8321d4a9a5790807bb667dd4fcb6327c13ce1eb1e.

Prueba METAL separada sin Hyprland con anfitrion temporal Cage
existente y UID ultra sin root. Cliente requiere GPU fisica;
3 cuadros, retiene 10s y vuelve consola. No es el compositor propio
independiente ni entrada EFI nueva. No matar Hyprland; salir con
Super+Shift+M, opcion 6 consola. Lanzador en A:/ULTRA/GRAFITO/probar.sh
(solo archivo independiente); desde consola:
sh /bmo/ULTRA/GRAFITO/probar.sh
Alternativa directamente: ultra-escritorio --nvidia -- /usr/bin/python3 /windows/Users/Salazar/Grafito-METAL/present.py
El ELF/Python viven en Windows y la copia ejecutable en /tmp. Informe
grafito-metal-wsi-* en HOME. La GPU fisica y la sesion Cage aun no
han sido comprobadas en METAL; se rechazo falta de hardware y
se conserva el visor previo. KMS directo de Grafito sigue pendiente.
