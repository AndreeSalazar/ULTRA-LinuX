# Grafito 0.53 — correcciones de uso diario

## Evidencia física 0.52

Reporte del usuario: Dying Light 2/Steam abre, pero hay tirones, Brave tarda en reaccionar, Super+S/Impr Pant guarda pero pega una captura anterior, y `notify-send` no muestra aviso. Centro de control sin amplificación disponible cuando la salida era virtual. La captura antigua que el usuario envió no es evidencia de la sesión actual.

Sesión experimental registrada: modo DRM 74973 mHz; 38 907 flips, 714.669 s; 71.96 FPS activos del compositor, p95 13 ms, 1458 intervalos tardíos, 865 pausas/intervalos lentos. 625 DMA deferred conservaron el frente; 9477 cuadros fullscreen; 1580 cargas de atlas (13 105 152 000 bytes acumulados), 0 readback DMA continuo. No confundir FPS del compositor con FPS de juego ni diagnosticar automáticamente un problema de hardware.

## Correcciones

- Captura completa: PNG recién guardado pasa a selección `image/png` propiedad del compositor; lectores asíncronos acotados y sin segunda lectura GPU. Se conserva la captura en disco y no se altera la selección si falla el guardado.
- Notificaciones: servicio Mako de sesión, capas Wayland Top/Overlay con atlas acotado y mezcla alfa ulterior a las ventanas, sin registro de contenido privado.
- Composición: no dibujar fondo/desktop ocultos por un único cliente DMA opaco fullscreen; mantener cursor, overlays, bordes, y sincronización. Caché por framebuffer de geometría de cursor sin cambios. Telemetría de intervalos de cinco segundos, no modificar reloj del controlador ni KMS.
- Centro de control: tarjetas, navegación adaptable, preferencias de pantalla guardadas para la siguiente sesión, apariencia y sensibilidad, prueba de avisos y mezclador asíncrono de aplicaciones/salidas. Identificar cada flujo con ID y serial actual; 500 % solo tras desbloqueo manual, sin aumentar volumen al desbloquear. El limitador de EQ no garantiza protección de ganancia física. HRTF real sigue sin verificar.

## Límite de esta versión

Captura regional: prototipo de geometría 5/5 y diseño separado; requiere estado modal de entrada, recorte Vulkan y regresión real. No conmutarla a un atajo inexistente. El objetivo de 74–75 FPS estables debe verificarse en metal con mismo juego/escena y ajustes. No se promociona a estable sin dichas pruebas.

## Validación 0.53

58 KMS + 9 Wayland, compilación sin XWayland, 10 integraciones QEMU. 20 pruebas de audio originales/nuevas + 4 EQ + 8 callbacks de configuración; PipeWire real, salida nula aislada: 500% confirmado, límite normal respetado, mute y restauración. Captura GTK real en QEMU 1030x760. Dos imágenes consecutivas copiadas exactamente y pegadas repetidamente; Mako real por D-Bus, atlas alpha y descarte. 2 073 600 píxeles equivalentes sin fondo oculto; cursor sin cambios cero bytes transferidos. Evidencia `evidencias/grafito-053-qemu-2026-12-26`. Fuente congelada 002131d697e0eb09e0d1a62688298044a6d284c87fb516e012b5fd4acdd70290, binario a64e84b59d5fef60b94c4d8415d17c62070d4045c06b2a23ead39390d7dc291a.
