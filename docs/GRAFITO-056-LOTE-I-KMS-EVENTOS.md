# Grafito 0.56 - lote I / P0 KMS por eventos

Referencias: [Gamescope DRMBackend](https://github.com/ValveSoftware/gamescope/blob/master/src/Backends/DRMBackend.cpp), [DRM/KMS del kernel](https://docs.kernel.org/gpu/drm-kms.html). Diseno original Rust, sin copiar codigo de Valve.

## Contrato de presentacion

- Solo una transaccion pendiente por CRTC. El productor Vulkan sigue esperando su fence actual. Se usa NONBLOCK + PAGE_FLIP_EVENT sin activar ASYNC (tearing). El ioctl atomico de una propiedad FB_ID incluye user_data unico creciente; parser acotado valida longitud, token y CRTC. La ruta confirma identidad del framebuffer tanto en plano como CRTC antes de retirar el anterior. No se reutilizan buffers con transaccion incierta.
- El ioctl UAPI fue contrastado con headers libdrm (0xc03864bc, struct 56 bytes, token offset 48, evento flip 32 bytes). Espera poll con despacho seat acotado a 4 ms mientras pendiente, timeout 500 ms. Un rechazo explicito de ioctl no soportado puede elegir rescate bloqueante; tras aceptacion, error o timeout aborta y restaura, no reenvia la misma transaccion. Restore limitado ante EBUSY y seat revocado.
- Reloj independiente del retiro: solo secuencia y timestamp monotonic validos alimentan FrameClock, sin predecir antes de dos observaciones consecutivas. Aun no usa predicciones para programar trabajo ni permite render GPU simultaneo con flip pendiente. El driver virtual puede entregar secuencia 0 reiterada; no se interpreta como latencia o FPS de pantalla.
- Preferencia opt-in en Gráficos / Presentación KMS, archivo regular pequeno ~/.config/grafito-present-mode, no symlink, valores event / blocking; default bloqueante mientras no haya validacion RTX. Se prueba clic + relectura real GTK en HOME aislado. QEMU estricto no usa fallback silencioso, nuevo argumento --seat-vm-flip-event exclusivo QEMU; supervisor conserva prueba bloqueante de 8 cuadros y añade 128 por eventos.

## Evidencia

QEMU 10.0.13 TCG cloud, Linux Debian 6.12.117, virtio_gpu, initramfs desechable 2 vCPU/1 GiB, sin discos ni red, seatd UID 1000 y capacidades cero, sin ventanas del usuario. Primer adaptador sin token/atado a secuencia falló por evento no utilizable, restauró. Adaptador final: 8/8 blocking, 128/128 event, 0 rechazos, 0 fallback, pending=false, front=0, DRM restore y seat release correctos. 127 muestras VBlank descartadas (secuencia 0 reiterada), prediccion no disponible. No es el kernel ULTRA ni RTX ni benchmark de fps. Logs y script del fixture adjuntos.

78 pruebas KMS, 10 Wayland, 1 Vulkan software offscreen, check sin XWayland, 43 Python. 116 fuentes exactas. 23 activos stage. No se montó ni instaló A:.

## Siguiente orden P0

1. Integrar feedback de una pantalla real RTX y pacing en el scheduler, distinguir idle de missed frames; no simular VBlank.
2. Separar submit Vulkan y recoleccion fence, despacho cliente mientras hay flip; mailbox acotado, nada de reutilizar memoria en vuelo.
3. Sync explícita por cliente y fences de KMS; comprobar importación, liberación y errores. No afirmar syncobj implementado.
4. Direct scanout con buffer cliente retenido y devolución al compositor al reaparecer overlays/cursor/captura. La admisión TEST_ONLY actual no es bypass.
5. Puntero por plano, popup XDG, perfiles NVIDIA/AMD y juegos. Mantener ruta de rescate y validacion metal.

ELF SHA256 f0e20083a82163fe84d80af01d9a029a521bd5c025acb5e7f6fb8c262569f3b6.
Native tests 3b8855319479ae3b3561215b6502351a4ca9a3ee217d18022ebd553c50ca2fef.
Bundle c9e72d004bfb10eebfcdbdb4c931e879bae3d4f9d8fe85a34a6581e47be73957.
