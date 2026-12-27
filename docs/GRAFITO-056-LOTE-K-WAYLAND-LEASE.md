# Grafito 0.56 · Lote K · Wayland durante espera GPU/KMS

Base: lote J, commit 99e225a. Ocho fuentes editadas, 116 archivos clasificados. Sin dependencias nuevas, demonios, cambios de driver, instalación ni bypass activo.

## Contratos
- P0 / SYNC-02, SYNC-07, SCH-04: al admitir la transacción, Wayland conserva el RendererBuffer de Smithay (propiedad de wl_buffer.release) y las claves Dmabuf de cada cliente DMA muestreado. El caché tiene protección adicional gpu_pending: ninguna poda durante submit, ni siquiera desde el callback de importación. Se mantiene el tope existente de memoria y texturas. SHM se copia a atlas privado y no necesita lease adicional en producción.
- P0 / BMO Invoke/Wait: identidad FrameId de la salida, máximo una transacción en vuelo, snapshot de hasta 4096 callbacks de la cohorte de superficies ya elegibles según la política existente (árboles de ventanas/capas/puntero). El callback frame es pacing de cliente, NO wp_presentation ni prueba de visibilidad individual; se mantiene esa distinción. Los commits posteriores no pueden recibir el callback de la transacción anterior. Completitud y orden preservados; exceso diferido a otro cuadro. Sin callback de éxito si la salida no ha confirmado el evento y el framebuffer. La destrucción de superficie cancela sus callbacks retenidos, sin evento done falso.
- P0 / SCH-04: coordinador de salida emite fases Prepare, WaitingForFlip y Confirmed. Observadores no pueden modificar Output (comparación estado completo); callback incluso en el último flip antes de cierre/deadline. La ruta bloqueante conserva confirmación de framebuffer y sigue como rescate. En estado ambiguo no se reutiliza ni reenvía el commit.
- P1 / SCH-06, SCH-10: durante timeout de espera GPU de hasta 4 ms o poll KMS de evento sin respuesta, se comprueba disponibilidad de listener/display Wayland y se despachan solicitudes con el backend real. No se reconstruye atlas ni se llama a pump XWM durante esas fases; al volver a Prepare se aplica la escena más reciente. El procesamiento de solicitudes Smithay puede tomar tiempo según el cliente; aún no hay deadline rígido por lote. Sin nuevo hilo ni polling ocupado; si el fence/evento llega antes de expirar, no se añade este sondeo. Entrada física sigue en Prepare.
- P1 / MET-06/08: estadísticas separan GPU/KMS dispatches, duración media/máxima de servicio y lease/callbacks; no se identifica esto con FPS del juego ni input lag. Perfil Vulkan opcional de J preservado.

## Evidencia reproducible
- 83 pruebas Rust KMS, 10 Wayland; build release y check sin XWayland. Dos pruebas reales Vulkan Lavapipe (fence/timestamps y shader 1920x1080) aprobadas.
- 3 transacciones de un cliente wl_shm/xdg-shell por protocolo real (Python + sockets Unix dentro del huésped QEMU, UID1000, sin red ni discos). Primer buffer sustituido mientras pendiente; se verificó ausencia de release y callback antes de confirmar, release tras retiro y callback del segundo commit separado. Identidad incorrecta y doble presentación rechazadas. Tercer callback cancelado al destruir superficie real pendiente, sin done falso. Se inyectó la misma clase de lease RendererBuffer con SHM en el banco porque el huésped no tiene DMA NVIDIA; eso prueba la propiedad de protocolo, no importación DMA física.
- QEMU TCG Debian 6.12.117 virtio_gpu: 8/8 bloqueantes, 128/128 eventos con observador confirmado (incluido último), restauración KMS/seatd. Cero observaciones de timeout KMS en ese dispositivo virtual (eventos demasiado rápidos), por lo que no se declara prueba integral de despacho durante flip real. El banco de protocolo sí fuerza dos despachos pendientes; el banco Vulkan fuerza tres esperas reales expiradas. Primera corrida falló por IDs del fixture; se corrigió el orden de creación de objetos, se conserva informe. En host cloud el socket AF_UNIX fue bloqueado por sandbox; se trasladó la prueba al huésped.
- No hay medida física RTX ni prueba simultánea Vulkan+DMA+KMS en NVIDIA. No cambiar límites, perfil ni A: sin autorización.

## Siguiente P0
1. Entrada física mientras espera con timestamp y coalescing seguros; medición A/B.
2. Mailbox 3 slots solo tras retención exacta de recursos por slot y recuperación. No reutilizar staging ni modificar descriptores en vuelo.
3. Probar explícitamente sync_file/syncobj y fences KMS en RTX; verificar feedback de reloj nativo. Activar bypass de cliente solo con estado visible, elegibilidad, lease hasta retiro real, retorno seguro al compositor y cursor/overlays/captura. Direct scanout de cliente sigue TEST_ONLY, composición activa.

ELF SHA256 e6ca184b2f709a8a52fd129b37bd162a3bd842d5ec9130b7d33bc52878c96ee6.
Native tests 283c09463c313aaf761d64c8b0ce3ea1ad9a81c5b4e897c544b92eb0ff62b4db.
Wayland tests 4f0a08957543399705c92ba3eb8d7bd45c6f763cb2f89a5f57e5e296b09e77bd.
Bundle 9dab0bc0149c3619c78bdc60e09e745bb20760ed435b6b929cf704db40ae106c.

Windows: 47 pruebas Python y 23 archivos de recursos aprobados; mapa 116/116 sin duplicados. Cinco planes SUPER GRAFO revisados (25 grupos pendientes), sin certificar metal.
