# Grafito 0.56 — presupuesto de CPU/GPU y madurez por carriles

Autor: Eddi Andreé Salazar Matos · 27-12-2026. Base instalada: 0.55, commit 006d3fa. No es autorización de instalación.

## Evidencia y cuello de botella
- El informe en A:/ULTRA/informe sigue siendo el de 0.53.1 (34 365 flips, 2 300 subidas, sin GRAFITO_CADENCE). No atribuirlo a 0.55. Observó media de fence 2.986 ms y commit KMS 8.542 ms; 75 Hz nativos (74.973 exactos) dan 13.338 ms. No sumar percentiles ni confundir con latencia de entrada o GPU.
- Eddi observó 66 FPS, 15.2 ms, picos hasta 32.6 ms, CPU 90 °C y GPU 93%. Steam instalaba un juego simultáneamente; falta una comparación controlada sin dicha carga.
- Ruta actual: evento → dispatch/input → scene/atlas → importar/esperar DMA → grabar/submit Vulkan → fence bloqueante → atomic commit bloqueante → comprobar FB → callbacks → siguiente cuadro. La cadena se serializa incluso para juego opaco. La presentación física Vulkan/KMS no es lo mismo que el bypass de framebuffer del juego.
- El render anterior descartaba dibujar el fondo en fullscreen opaco, pero actualizaba la malla de UI oculta (incluyendo hora y claves de estilo). El lote A separa esa preparación, conserva cursor y reconstruye la base inmediatamente al volver al escritorio. No altera sincronización GPU/KMS.

## Jerarquía de trabajo
| Grupo | Prioridad | Regla/contrato | Aceptación |
|---|---|---|---|
| H0 Recuperación | P0 | GUARD-01..08 y salida reversible; supervisión externa solo después de definir timeout y propiedad | pérdida seat/driver inyectada; consola restaurada |
| H1 Presentación | P0 | SCH-04, SYNC-02/03/07: token de transacción y retiro del framebuffer solo al completar | commit fallido, EBUSY, evento atrasado, retiro exacto; prueba física |
| H2 GPU | P0/P1 | DMA-BUF, cursor y overlays, fences por buffer, caché de capacidad no de readiness | fotogramas del juego directo con fallback y evidencia; no perder capturas |
| H3 Planificación | P1 | coalescer eventos con plazo por monitor, separar render/submit/flip; un presupuesto por salida | p95/p99 y gaps, wakes/s, CPU por hilo, comparación 60/74.973 Hz |
| H4 Clientes | P2 | Wayland xdg_popup/subsurface y XWayland override redirect son rutas separadas | menú GTK/Qt/Brave/X11 con flechas, Enter, Escape y foco al cerrar |
| H5 Escritorio | P2 | copiar/pegar, captura regional modal, atajos, drag/drop, persistencia | pruebas reales y rollback |
| H6 Servicios | P1/P2 | telemetría, notificaciones y control sin sondeos en ruta crítica | latencia y CPU bajo Steam/SSD, sin hilos residentes innecesarios |
| H7 UI | P3 | Cabina avanzada: ruta real, bloqueos, percentiles, ciclos y uso de RAM/VRAM | no indicadores inventados; captura framebuffer |

## Lote A: implementado, gate Linux superado; QEMU/metal pendientes
- `render_policy::Scene`: política portable no_std sin propiedad de FD. Enum de motivos de composición, nunca declara bypass activo. Diagnóstico periódico `GRAFITO_SCANOUT_ROUTE` y contador final; distingue cursor software, captura, capa, formato/plano/ventanas y falta de transacción real.
- `Draw::update_for_frame`: evita reconstruir o subir malla del escritorio tapado; conserva cursor (incluso software) y estado de cada framebuffer; decoración/bordes fuerzan actualización. No se actualiza la clave de caché durante ocultación. La reexposición vuelve a validar.
- `scanout_candidate`: elimina Vec temporal al verificar que hay exactamente un rectángulo visible; mantiene tamaño, clipping, alpha, formato, stride, offset y demás límites.
- Pruebas core y variante no-alloc en Windows. Vulkan software debe demostrar 100 cambios de escritorio ocultos y cero bytes de subida con cursor inmóvil; recuperar la malla al destapar. Esta no es una medición de FPS.

## Lote B: transacción de salida y bypass (pendiente)
1. Separar la propiedad de FB de compositor de la del cliente y de la cola de presentación. Mantener hold fuerte del buffer visible hasta flip de retiro confirmado.
2. Preparar FB de cliente eligible: mismo dispositivo, resolución/transformación/crop/formato/modifier/stride; excluir capas, decoraciones, cursor software, capturas y condiciones no soportadas. Probar atomic TEST_ONLY sin publicar como activo.
3. Usar un acquire fence verificable del buffer actual; nunca reutilizar un resultado de readiness de una generación anterior. Si la GPU/driver lo negocia, pasar dependencia al KMS; cualquier fallo usa composición.
4. Introducir evento pageflip con identidad de transacción; manejar EBUSY, timeout ambiguo, hotplug, revoke, restore, fallback. Nunca liberar por timeout ni hacer commit sobre FB vivo sin transición.
5. Solo después activar una prueba explícita aislada. Confirmar framebuffer real y vuelta a composición en captura, popups o cursor; QEMU/software no certifican RTX 3060.
6. Medir ruta activa por cuadro, duración de fases, bloqueos agregados; A/B en mismo juego/escena/cap. Mantener Hyprland y 0.50 de rescate.

## Protocolo físico
Tres tandas de 60 s por modo, mismo juego/escena, resolución/cap/Proton/driver, Steam instalador detenido y temperatura ambiente comparable. Registrar intervalo render y presentación, p50/p95/p99, 1% low del juego, CPU por hilo, frecuencia/temperatura, I/O PSI y latencia SSD. Repetir una tanda con Steam instalando para separar saturación de almacenamiento. No forzar frecuencias, prioridades RT ni desactivar OOM. Preservar 0.55 hasta que el gate se supere.

## Referencias históricas y decisiones para Grafito (27-12-2026)

- [Weston 1.0 (22-10-2012) y 1.0.4 (24-01-2013)](https://wayland.freedesktop.org/releases.html): el mantenimiento corrigió un consumo de CPU en el código de planos. [Objetos de salida](https://wayland.pages.freedesktop.org/weston/toc/libweston/output.html) y [pruebas VKMS](https://wayland.pages.freedesktop.org/weston/toc/test-suite.html). Separar salida por monitor, damage, reloj y submit; banco aislado, nunca equiparar VKMS con RTX.
- [Mutter 2020](https://blogs.gnome.org/shell-dev/2020/07/02/splitting-up-the-frame-clock/) separó el clock por vista; [GNOME 3.38](https://blogs.gnome.org/shell-dev/2020/09/08/the-road-to-mutter-gnome-shell-3-38/) añadió bypass fullscreen; [transacciones 2023](https://blogs.gnome.org/shell-dev/2023/03/30/ensuring-steady-frame-rates-with-gpu-intensive-clients/) explican cómo un cliente de GPU lento roba plazos al compositor. Grafito debe conservar el último buffer listo y aislar los que esperan; no enviar callbacks/release de imágenes no presentadas.
- [KWin 2023](https://zamundaaa.github.io/wayland/2023/08/29/getting-rid-of-cursor-stutter.html) separó hilo DRM de render/entrada para poder commit cerca del plazo y mantener cursor fluido. [KWin 2024](https://zamundaaa.github.io/wayland/2024/06/25/fixing-kwin-perf-on-old-hardware.html) habilitó buffering triple adaptativo según predicción de duración, con cola y timestamps; no forzarlo para todas las GPU. [KWin 2026](https://zamundaaa.github.io/wayland%2C/graphics/drivers/2026/06/24/display-next-hackfest.html) aún discute plazos y blocking modeset. Regla: no fijar lead universal; medir GPU y CPU separadamente, no adelantar dos frames para el mismo vblank.
- [wlroots damage 2017](https://github.com/swaywm/wlroots/issues/192), [scene graph](https://github.com/swaywm/wlroots/blob/master/include/wlr/types/wlr_scene.h). Damage local y por buffer, no redibujar por un cambio que no afecta salida. [Regresión confirmada](https://github.com/swaywm/sway/issues/8206) muestra que modifier incorrecto puede romper scanout, incluso en AMD multi-GPU. Registrar causas y volver a composición estable.
- [Compton / xcompmgr](https://github.com/chjj/compton) ya advertía parpadeo en transiciones de bypass. [Picom timing](https://github.com/yshui/picom/issues/147) documenta retardo al mover ventanas. [Picom manual](https://github.com/yshui/picom/blob/next/man/picom.1.adoc) programa render cercano a vblank, por daño; [CPU sin vsync](https://github.com/yshui/picom/issues/1248) explica que bucle ilimitado aumenta consumo. Diferencias X11/Wayland: no copiar el mecanismo unredirect, solo la política revocable acotada.
- [Wayfire](https://github.com/WayfireWM/wayfire) separa plugins y efectos sobre wlroots, inspirado en Compiz; [seguimiento Vulkan](https://github.com/WayfireWM/wayfire/issues/1672) ilustra que el renderer no equivale a terminar todas las integraciones. Grafito conserva estética fuera del núcleo crítico y no introduce proveedores auxiliares sin necesidad.
- [Mutter febrero 2020](https://blogs.gnome.org/shell-dev/2020/03/02/this-month-in-mutter-gnome-shell-february-2020/) apartó I/O del hilo principal y cacheó zona horaria. Lote A Grafito: se elimina el recorrido periódico /proc/self/smaps_rollup de la ruta de render. PSS se toma explícitamente al final de la sesión; Equipo conserva su lector bajo demanda. No se añade daemon ni se atribuye un pico concreto a PSS sin medición.

Organización: patrones de arquitectura, no copia de código. El historial de proyectos veteranos prueba que los fallos de pacing, buffers, transición y CPU ocurren independientemente de la API de render. El objetivo Grafito no es forzar FPS sino conservar los plazos con mínimo trabajo y fallback verificable.

## Verificación de lote A
- Banco nativo de Rust Windows 54/54, no-alloc PASS. Linux Rust 1.101: KMS 68, Wayland 9, core 54, prueba Vulkan software lavapipe 1 (132 en total); variantes no-XWayland y no-alloc compilan. Prueba Vulkan: 100 cambios de malla oculta, 0 bytes transferidos, reconstrucción al volver; cursor estable y atlas parcial/captura exactos. ELF e72b02184f6c68d05a35f46a30efe26142b9d3a253815ece3e1cbf74c780ca82. No certificado en RTX ni instalado.

SUPER GRAFO: cuatro planes persistentes (ownership 5, render 5, scheduler 5, escritorio 9), 24 grupos de impacto pendientes. Ver `evidencias/grafito-056-2026-12-27/grupos-super-grafo.json`; no se marcan comprobados por coincidencia léxica. QEMU diferido por RAM libre 5.4 GiB y sesión Steam activa. A: intacta.

## Mapa granular de propietarios (27-12-2026)

El manifiesto `GRAFITO-056-MODULOS.json` asigna los 101 archivos versionados de Grafito a H0–H7 o AUX (entradas, manifests, fixtures y evidencias). Un solo responsable principal por archivo, con rol y gate por grupo. El auditor `python scripts/verificar_grafito_modulos.py --self-test` falla ante archivo nuevo sin clasificar, duplicado, ausente o ruta inválida. `--changed-since COMMIT` identifica propietarios tocados, no dependencias transitivas; SUPER GRAFO complementa el alcance. Snapshot con huellas en `evidencias/grafito-056-2026-12-27/inventario-modulos.json`.

Deuda por fronteras a estudiar: vulkan_bridge.rs 2775 líneas, wayland-lab/src/lib.rs 1553, core/src/lib.rs 1233 y shell_scene.rs 1175 (incluye pruebas y comentarios, no equivale a complejidad). Prioridad práctica: extraer coordinador de frames y diagnósticos de Vulkan, separar protocolo Wayland de política, mantener shell visual fuera de camino crítico. No mover archivos existentes hasta probar cada frontera. El mapa es un contrato de organización, no prueba de aislamiento efectivo ni mejora FPS.
