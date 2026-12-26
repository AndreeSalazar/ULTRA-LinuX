# Grafito 0.55 - ruta de ventanas y microtirones

Autor Eddi Andreé Salazar Matos. Fecha 26-12-2026. Base instalada 0.54 commit 5c83594, laboratorio nuevo no instalado.

## Evidencia y limites

Eddi reporta microtirones de Brave con 0.54. Dying Light 2 funciona en metal (63 FPS observado, CPU 87 °C, GPU 67 °C); su captura previa 60 FPS CPU 84 °C era otra escena y no permite atribuir mejora termica ni FPS. El informe A: recuperado tras volver a Windows contiene los mismos 34 365 flips, 2 300 subidas y 19 077 120 000 bytes que la base 0.53.1; no tiene los marcadores de 0.54. No utilizarlo como nueva evidencia. Se requiere salir normalmente de Grafito y guardar el informe de latencia antes de reiniciar.

## Lote A: menor trabajo real, no solo promesas

- Normalizar una interseccion de superficie/clip/atlas por ventana, copiar solamente las filas y columnas privadas visibles, camino XRGB opaco sin aritmetica alfa; ARGB conserva exactitud de formula anterior. El buffer compartido nunca se vuelve una referencia Rust.
- Union de rectangulos SHM antiguos y nuevos como daño conservador. Limpiar solo union, componer ventanas en orden original. Aun no es daño fino por commit de Wayland: una ventana grande puede ocupar toda la region. No redibujar/transferir fuera de la union.
- Transferencia Vulkan parcial con staging compacto; verificar generacion anterior exacta, si no coincide subir textura completa, incluida primera inicializacion. Los mismos fences y barreras permanecen.
- Contadores full/partial/bytes reales registrados en `GRAFITO_SHM_TRANSFER_STATS`; el contador anterior contabilizaba toda la textura por cambio de generacion.
- Banco de pruebas: conversion 256 valores alpha vs referencia, clipping negativo, region antigua/nueva, guardia de generacion. La prueba Vulkan software compara framebuffer completo de una region 17x13 contra upload completo, y comprueba pixel modificado. 884 bytes frente a 3 686 400 bytes por textura 1280x720; esto es el caso sintetico, no ahorro de Brave en metal.

## Lote B: observabilidad y menos heap

- Wait usa pila de 96 pollfd (32 entrada, 48 DMA, 3 sockets); solo se pasan entradas reales. Se mantiene timeout 40 ms para revocacion del seat. Sin alloc por wait y sin reducir la seguridad de KMS.
- No mezclar long gaps con reposo: `GRAFITO_CADENCE` reporta todos los intervalos y los sin espera idle, p95/p99/max, y separa observacion DMA, idle, ambas o ninguna. Una clasificacion no prueba causalidad.
- Atlas top reutiliza capacidad de Vec cuando la geometria no cambia, no altera alfa ni orden.
- `ultra-menu` incluye canal/version en informe, para no confundir registros previos.

## Siguiente gate

Comparar misma pagina de Brave, scroll y video, misma GPU y frecuencia; registrar ciclos/instrucciones compositor por segundo y frame, p95/p99 real, I/O PSI, bytes y esperas. No afirmar mejora en FPS ni temperatura solo por pruebas de laboratorio. Direct scanout de cliente sigue desactivado; siguiente fase P0 commit no bloqueante con eventos, recuperacion device loss y guardia externa. No cambiar clocks, OOM, kernel o driver.

## Contexto historico

OpenGL tambien tuvo fallos dependientes de equipos: [Mesa 10.0.2 Intel/WebGL](https://docs.mesa3d.org/relnotes/10.0.2.html), [Mesa 10.0.5 Radeon](https://docs.mesa3d.org/relnotes/10.0.5.html), [Mesa 17.1.6 Intel fence](https://docs.mesa3d.org/relnotes/17.1.6.html). No implica que una API sea siempre mas rapida; Vulkan desplaza responsabilidades de sincronizacion y memoria al compositor.

Benchmark CPU privado en Windows: mediana 7 repeticiones, bytes exactos. Opaco 1080p 10229→1524 µs (6.71×); opaco clip 400x250 690→81 µs (8.52×); alpha clip 686→441 µs (1.56×). Solo conversion de pixeles privados, no mmap, GPU, KMS ni FPS. [Registro](../evidencias/grafito-055-2026-12-26/shm-cpu-bench-windows.txt).

Lote E final exacto fuente 0d94b991ac981006d5f7c10da77260e7ee335508e6ff36b6b8302d160ae14cb7, ELF 124b4a8b3fd1f17917b5aa6ca4046f86f522825d48b9e6e910bde4461eb435e5. 68 KMS + 9 Wayland + 51 core PASS, variante no-XWayland/no-alloc PASS. Lavapipe headless: GRAFITO_SHM_DAMAGE_PASS partial_bytes=884 full_bytes=3686400 exact_pixels=true; GRAFITO_CAPTURE_WINDOW_PASS width=21 height=15 bytes=1260 exact=true. [Log](../evidencias/grafito-055-2026-12-26/software-vulkan.log). [Costumbres Hyprland](GRAFITO-055-COSTUMBRES-HYPRLAND.md). SUPER GRAFO tres planes: atlas 7 grupos, cadencia 5, habitos 6; las agrupaciones no prueban funcionalidad.

QEMU final exit0, 8/8 flips transaccionales y restauracion, 10/10 pruebas especiales incluidas capturas y atlas parcial con igualdad de pixeles, 138 pruebas Rust/Linux contando 68 KMS+9 Wayland+51 core+10 especiales. Cadencia clasificada observada en VM. No se prueba rendimiento de Brave ni scanout RTX. [Informe QEMU](../evidencias/grafito-055-2026-12-26/qemu-report.txt).
