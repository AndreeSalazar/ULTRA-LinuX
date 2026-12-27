# GRAFITO 0.56 · Lote R · Escritorio y Juegos

27 de diciembre de 2026 · Base local `129edc7` · Laboratorio

![Vista de Prisma con el puntero sobre Juegos](../evidencias/grafito-056-2026-12-27/lote-r/grafito.png)

## Uso en la próxima sesión que incorpore este código

En Configuración → Apariencia → Fondo de escritorio, elegir **Prisma** y volver a iniciar GRAFITO. Se conserva la selección previa de fondo y Lumen sigue siendo la opción predeterminada. Las ventanas que decora GRAFITO llevan los controles de cerrar, minimizar y maximizar a la izquierda. Las que dibujan su propia cabecera conservan su diseño.

| Acción | Resultado esperado |
|---|---|
| Clic en el mando del dock o Super + J | Abre Juegos o recupera su ventana, incluso minimizada o en otro espacio. |
| Biblioteca | Ofrece Steam mediante XWayland, Heronite y el monitor de juegos. Si falta un ejecutable de Steam, el lanzador muestra el motivo y permanece abierto. |
| Antes de jugar | Permite revisar Equipo, Almacenamiento y Sonido. |
| Rendimiento | Abre el diagnóstico con Super + F11, marca una incidencia con Super + Shift + F11 y muestra el informe gráfico con Super + Shift + G. |
| Super + Alt + F11 | Alterna pantalla completa. |
| Super + Shift + A | Alterna efectos reducidos en la sesión. |

## Contratos y límites

- **H4 y H5 · INPUT-01, INPUT-06.** El núcleo reconoce la ventana del lanzador por identidad o título exacto. El adaptador Wayland aplica la política de foco. El clic, el atajo y la solicitud del lanzador comparten la acción de Juegos con un plazo de dos segundos para evitar lanzamientos repetidos mientras aparece la ventana. Los controles del escritorio consumen el clic y su liberación. Se respetan la captura del puntero y la pantalla completa. Tres solicitudes de evdev usan el tipo de ioctl del destino GNU o musl.
- **H7 · UI-10.** El dock incluye ocho iconos vectoriales, marcas de actividad y ayuda al pasar el puntero. El dibujo y los clics comparten rectángulos. Prisma usa geometría fija sin procesos adicionales. La prueba de estrés cubre ocho grupos de doce ventanas visibles o minimizadas, con el puntero sobre cada icono, a escalas de 1, 1,5 y 2. Se exigen menos de 20 000 vértices para el dock y menos de 300 000 para la escena.
- **Sesión de juegos.** Las comprobaciones de Steam se limitan a la opción de compilación y los ejecutables locales. Queda por comprobar la sesión real, incluidos el inicio de XWayland, la aceleración, la cuenta y Proton. Se conservan las rutas existentes de Vulkan, presentación y recuperación.

## Evidencia

- [Render de laboratorio](../evidencias/grafito-056-2026-12-27/lote-r/render.log) en Windows con Vulkan y RTX 3060, 1280 × 720, 28 068 vértices y una llamada de dibujo. La escena temporal usó el reloj 19:31, el puntero en (721, 670), tres ventanas de ejemplo y valores simulados de pantalla, CPU y RAM. El tiempo incluye inicialización y lectura de la captura. El programa normal conserva su inicio habitual.
- [Rust](../evidencias/grafito-056-2026-12-27/lote-r/rust.txt) aprobó 70 pruebas del núcleo y 38 de Vulkan. La comprobación de tipos para Linux GNU pasó con XWayland y sin las funciones predeterminadas. Sigue el aviso previo sobre `fetch_update`. Falta enlazar el compositor completo en Linux.
- [Python](../evidencias/grafito-056-2026-12-27/lote-r/python.txt) aprobó 50 pruebas y las comprobaciones adicionales de SVG y requisitos de Steam con interfaces simuladas.
- [QEMU](../evidencias/grafito-056-2026-12-27/lote-r/qemu-r.log) arrancó ULTRA 7.3.0-rc7 con TCG, dos CPU, 768 MiB, sin red y un disco virtual temporal. Pasaron 70 pruebas del núcleo y 32 del conjunto aislado de entrada, atajos y estado de escritorio, más el recolector C del lote Q. Se omitió la prueba de reloj evdev que requiere uinput. El conjunto musl usó el lector evdev, la entrada sin los métodos de conexión a NativeSession, el histograma de tiempos y el constructor del escritorio. La prueba cubre la generación de acciones. Falta comprobar su entrega a ventanas reales. [Huellas de los artefactos locales](../evidencias/grafito-056-2026-12-27/lote-r/SHA256SUMS).
- [SUPER GRAFO](../evidencias/grafito-056-2026-12-27/lote-r/super-grafo.json) revisó cinco planes y 26 grupos pendientes. Registró 15 archivos modificados, 115 indexados, 88 enlaces locales y cero ciclos detectados. Quedan 935 referencias sin destino local y 22 alertas heurísticas de seguridad por revisar. El mapa de propiedad cubre 120 archivos sin duplicados.

## Antes de reemplazar la sesión de rescate

1. Respaldar y comprobar el volumen FAT32 que figura con reparación pendiente antes de escribir una imagen. Conservar 0.50 estable, 0.52 C y el rescate Hyprland.
2. En la sesión Linux de prueba, abrir Juegos dos veces, minimizar y recuperar desde otro espacio. Probar Steam, sus menús, una partida con Proton, ratón relativo, Alt + Tab, audio y retorno al escritorio. Verificar suspensión y recuperación de la sesión.
3. Comparar el mismo juego y escena en la RTX 3060 con la misma resolución y límite de cuadros. Registrar tiempos de cuadro p95 y p99, pausas largas, uso y temperaturas de CPU y GPU. Separar los FPS del juego de los eventos de presentación del compositor.

Para volver al código del lote Q se puede revertir el commit R en una rama de prueba. Este lote no cambia el arranque, la imagen física ni las sesiones de rescate.
