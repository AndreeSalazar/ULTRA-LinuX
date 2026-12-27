# Grafito 0.56 — lote B. Responsabilidades y trituradora acotada

Estado: laboratorio, sin instalación en A:. El compositor 0.55 experimental y el rescate permanecen intactos.

## Cambios realizados
- Se extrajeron 13 módulos: capacidades, preflight, sesión, recursos y render Vulkan; pruebas Vulkan/KMS; superficie, selección, shell, Pixman y runtime Wayland; pruebas núcleo y escena. Los cuerpos originales y nombres de pruebas se conservaron.
- Vulkan bridge: 2775 a 363 líneas; Wayland lib: 1553 a 635; núcleo lib: 1233 a 906. Las pruebas separadas de 1309 líneas y shell_scene de 1022 siguen registradas como deuda.
- Inventario de 116 archivos, 9 grupos, cero duplicados y cero no clasificados. SUPER GRAFO: dos planes persistentes, 5 grupos y 25 archivos de impacto para refactor, 5 grupos y 15 archivos para trituradora; permanecen pendientes de verificación integral.
- Entrada evdev: hasta 32 registros por lectura, presupuesto de 128 registros por dispositivo por iteración. Conserva orden y sincronización SYN_DROPPED, no registra teclas y evita reintentos EINTR sin límite. El fixture Linux midió 128 lecturas antiguas contra 4 lecturas agrupadas para los mismos 128 registros. No es una medición de latencia física.
- Mailbox portable de tres slots: admisión acotada, tickets por generación y serial, último frame listo, descarte únicamente de frames ya completados que quedaron obsoletos, protección de visible/pending, timeout no autoriza liberar. Cinco pruebas del contrato. Todavía NO conectado a KMS ni al render físico.

## Reglas estrictas
1. El dueño de la cola decide admisión y obsolescencia, nunca libera una imagen en GPU/pantalla.
2. No se pierde teclado/botones ni se sintetiza sincronización; procesar entradas en bloques, ceder al siguiente carril.
3. Fences, flip y revocación son eventos; esperar sin bucles ocupados; no marcar bypass activo hasta el pageflip confirmado.
4. Ante error no ambiguo, fallback controlado; ante timeout ambiguo, conservar los recursos hasta resolver/revocar.
5. Menús XDG: el handler actual llama popup.send_popup_done() incluso al crear un popup. Se aisló en shell_protocol.rs; corregir posición, grab, vida, render e interacción y probar GTK/Qt/Brave por separado de XWayland. No afirmar corrección funcional todavía.
6. Siguiente puerta: propiedad del framebuffer, DRM atomic NONBLOCK y evento de retiro; integrar mailbox y pacing solo después de pruebas de eventos atrasados, EBUSY, pérdida de seat y retorno a composición.

## Evidencia
Linux: 70 KMS, 9 Wayland, 67 núcleo y 1 escena Vulkan = 147 pruebas superadas, además de checks no-X/no-alloc. Windows: núcleo 67 y no-default-features. Mesa software: 100 cambios de UI oculta, 0 bytes de subida, reconstrucción al destapar; SHM parcial 884 vs 3686400 bytes con píxeles exactos; captura 21×15 exacta.

Las 116 huellas normalizadas de fuentes Linux y Windows coinciden. El ELF release se compiló en Linux (GLIBC máxima 2.39).
- ELF: d699944597e5bd3d7a0621249119db7a57a81596282fc93342a45172ca767280
- Native tests: eb50466977526f8b4e8738cbcd36e9efa04499d6fa8ca99b76e7f2528dec334c
- Fuente tar SHA256: d291fe8642ac38afab3f55a07dab3d1afec7a3fb5d153126cd144c2320881ec0
- Bundle SHA256: 2d9373b9b0e7530cd8ab041cffe7791989577057990db227f664dbc25eca6411

No hay mejora de FPS/temperatura certificada. QEMU aislado pendiente, luego RTX 3060 físico en A/B repetible con Steam sin descargar; medir frame p95/p99, CPU por hilo e I/O, no tocar clocks ni prioridades RT. Mantener recuperación y 0.55 hasta aceptación.
