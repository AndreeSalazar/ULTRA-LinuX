# GRAFITO 0.56 · Lote Q · Juego, capturas y diagnóstico

27 de diciembre de 2026 · Base `8fbd8ef` · Cambios locales de laboratorio

GRAFITO conserva su sesión Wayland y su ruta Vulkan → DRM/KMS. El nuevo atajo toma la combinación de teclas del escritorio de rescate. Funciona con la política de GRAFITO, sin lanzar Hyprland, usar `hyprctl` ni cambiar la configuración de otro compositor.

## Qué cambia al usarlo

| Acción | Efecto |
|---|---|
| Super + Shift + A | Alterna los efectos reducidos durante la sesión. Al restaurarlos se respetan el material elegido y el modo de juego. |
| Super + F11 | Abre el diagnóstico de juego. Se corrigió la ayuda del escritorio. |
| Super + Alt + F11 | Alterna pantalla completa. |
| Super + S o Impr Pant | Pide una captura completa. |
| Alt + Impr Pant o Super + Impr Pant | Pide la región visible de la ventana enfocada. |

## Presupuesto y contratos

**H2 y H3 · SYNC-02/03, DMG-01, SCH-07.** El importador reutiliza el vector de dibujo. Las barreras de propiedad se preparan una vez por imagen distinta, conservan el orden de aparición y se invierten para devolverla. Un cuadro con un único recorte evita insertar en la tabla hash. El límite sigue en 48 imágenes. Un exceso devuelve error antes del envío. Se mantiene la consulta de disponibilidad por intento, la espera de la GPU, la confirmación del framebuffer y la liberación de clientes. Las listas de dibujo pueden crecer cuando aumenta el número de recortes.

**H3 y H7 · DMG-01, MET-09.** Después de un cuadro de juego opaco que cubre el escritorio, se aplazan el recorrido de ventanas del dock, la lectura de títulos y las consultas periódicas del panel. El cuadro actual vuelve a comprobar cobertura. Al aparecer un borde, una notificación o una ventana, se actualiza el modelo antes de dibujar el escritorio. Los cambios externos de sensibilidad y apariencia pueden tardar hasta que vuelva a verse el escritorio. El contador `GRAFITO_DESKTOP_WORK` registra los cuadros consecutivos con ese ahorro.

**H2, H4 y H6 · UI-01/02.** Tras la señal de Vulkan y la confirmación de KMS, el hilo del compositor copia los píxeles solicitados y entrega memoria propia a un trabajador temporal. El trabajador codifica el PNG y lo escribe con un búfer de 64 KiB. Hay una captura en curso como máximo. El límite de 3840 × 2160 implica hasta 31,64 MiB adicionales de píxeles en CPU durante una captura. Las peticiones simultáneas se rechazan con `reason=busy`. El contador `post_flip_copy_max_us` incluye copia y lanzamiento del trabajador. La copia sigue pudiendo demorar el cuadro siguiente.

La publicación usa un enlace duro al archivo completo sin reemplazar otro destino. Requiere un sistema de archivos compatible en la carpeta de capturas. En caso de fallo se conserva el portapapeles anterior. Un cambio de selección de Wayland o una importación de X11 durante el guardado impide publicar una copia obsoleta. Al salir normalmente, una vez restaurada la salida, se espera hasta 750 ms. Un almacenamiento bloqueado puede dejar un temporal oculto.

**H0 · GUARD-06/08, MET-06.** El resumen de apagado admite nueve formatos nuevos con validación de campos, etapas y límites numéricos. Incluye pausas y reanudaciones, esperas de Vulkan, tiempos GPU, transferencias SHM, capturas y trabajo omitido. Mantiene los límites de 256 KiB leídos y 128 registros completos. El cambio requiere reconstruir el initramfs para llegar al equipo.

## Resultados y límites

- [SUPER GRAFO](../evidencias/grafito-056-2026-12-27/lote-q/super-grafo.json) revisó cinco planes, 25 grupos pendientes y las huellas de los 14 archivos de GRAFITO. Indexó 114 archivos y 87 enlaces locales sin detectar ciclos. Hay 929 referencias sin destino local y 22 alertas heurísticas de seguridad pendientes de revisión. El mapa de propietarios cubre 119 archivos en nueve grupos.
- [Comprobaciones](../evidencias/grafito-056-2026-12-27/lote-q/checks.log) de Rust para Linux GNU con y sin XWayland y 50 pruebas Python aprobadas. Queda un aviso previo de API obsoleta en `capture_clipboard.rs`. La comprobación de tipos no enlaza el ejecutable final.
- [QEMU](../evidencias/grafito-056-2026-12-27/lote-q/qemu-q.log) arrancó ULTRA 7.3.0-rc7, TCG de dos CPU, 768 MiB, sin red, con un disco virtual temporal de pruebas. Pasaron 69 pruebas del núcleo, 15 del conjunto aislado y las pruebas C de recolección de procesos y conservación de métricas. El conjunto aislado usó el escritor, los atajos, el estado del escritorio y las estructuras de barreras con identificadores sintéticos. Las pruebas C se compilaron con Zig para musl, con aserciones activas. Se ejecutaron como proceso de prueba. El PID 1 de la imagen de laboratorio permaneció intacto. [Huellas](../evidencias/grafito-056-2026-12-27/lote-q/SHA256SUMS).
- [Comparación PNG](../evidencias/grafito-056-2026-12-27/lote-q/bench.log) en Windows con Rust optimizado, 11 iteraciones alternadas por formato y píxeles sintéticos de 1920 × 1080. Se compararon los bytes completos contra el codificador de la base. La mediana de BGRA pasó de 43,02 a 28,02 ms y la de RGBA de 43,26 a 28,18 ms. El resultado fue idéntico byte por byte. El ensayo mide codificación en memoria y excluye GPU, presentación, disco y juego.

## Antes de instalar

1. Compilar y enlazar la sesión completa en el taller Linux. Probar en Wayland y XWayland una copia de texto posterior a la captura, fallo de disco, pulsaciones repetidas, salida durante guardado y retorno al escritorio desde juego con bordes y notificaciones.
2. Comprobar la imagen y el apagado completo en una máquina virtual desechable. Respaldar y resolver la advertencia FAT32 antes de escribir en A:.
3. En la RTX, repetir la misma escena con idéntica resolución, frecuencia, VSync, límite y versión de Proton. Registrar por separado los mínimos del 1 % del juego, p95/p99 y pausas sin reposo del compositor, tiempos GPU y ruta KMS. Ensayar capturas por separado. Se conserva por defecto la presentación bloqueante. La opción por eventos requiere comparación física. El triple búfer y la presentación directa siguen fuera de producción.

**Reversión.** Conservar la imagen instalada mientras se valida el lote. Si falla una prueba, retirar conjuntamente los cambios de captura, escritor y selección. Las optimizaciones DMA y del escritorio pueden revertirse por separado manteniendo los contratos previos. Se conservan el canal estable y el rescate.
