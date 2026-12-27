# Grafito 0.56 · Lote N · cohortes Wayland del mailbox

Base: M, 0198b22. Tres fuentes modificadas, sin nuevos módulos. P0: propiedad de buffers, reprogramación de solicitudes y confirmación por identidad. Sin activar en escritorio físico.

- Dos cohortes como máximo, una sola GPU en fase Rendering, un solo commit aceptado Pending; 4096 callbacks capturados como presupuesto TOTAL. Tipo FrameKey distingue doble y mailbox. Identidad epoch/serial/slot; no se admite ticket repetido, de otra época o slot todavía ocupado.
- La reconstrucción de escena experimental sólo es legal después de que el propietario Vulkan haya confirmado todos los productores; KMS puede seguir reteniendo una salida previa. El pump tradicional continúa rechazando todo frame pendiente.
- Un descarte sólo se permite en Ready demostrado: nunca Rendering/Pending. Los callbacks de ritmo NO son feedback wp_presentation; no se publican al descartar. Si una cohorte posterior ya capturó la misma surface, sus callbacks se anteponen en orden de generación sin superar presupuesto compartido; de lo contrario vuelven a las solicitudes de la surface viva. Se destruyen callbacks de surfaces muertas. Retiro de lease separado de confirmación de salida; no se confunde timeout con liberación.
- La confirmación de salida sólo ocurre cuando el coordinador haya comprobado la identidad del evento KMS y framebuffer; la API de laboratorio no hace ioctl ni certifica la GPU. Mantener el camino normal de doble buffer.

## Evidencia
69 pruebas core, 89 KMS, 10 Wayland, noalloc y no-X. QEMU UID1000 sin caps: regresiones KMS bloqueante/event/mailbox, lease, input lock/confine, uinput. Nuevas pruebas reales por socket Wayland: 3 admitidos, 2 presentados, 1 cancelado y 1 reprogramado, 3 callbacks sin duplicar; 2 admitidos, 1 presentado, 1 obsoleto, 2 callbacks en orden. Se verificó rechazo de tickets stale/fases indebidas y pin real de wl_buffer en fixture SHM. KMS virtual y cliente real son pruebas separadas, no una prueba del compositor Vulkan integrado ni RTX física.

Siguiente: orquestador integrado con recursos Vulkan por slot, presupuesto de VRAM y preflight de commit antes de ioctl. Modo experimental opt-in y sólo tras gate. Sin bypass, sin tocar A:, ni 0.55, ni 0.50 estable.

ELF SHA256 213e1b0b37c70fa3f2d7c72f183ed486e233f84fca494a1d6f34f09518537b2d.
Native tests a078c5a733e87f8d4470621e22bdfae9a2fe567d1c8a2c54853cdb79421f0be8.
Wayland tests 26e3ef258dc60246669ddea5eb3ae48949911eed8663816e918bf62e7d892b81.
Bundle 49d8d35cf81f067e9a862a89d181c4089cd56b1627cfcbd3dbf8ff30cac11261.
Windows: 47 pruebas Python, 23 recursos, 116/116 fuentes; 5 planes SUPER GRAFO revisados. Se registra deuda de separación por frontera de responsabilidad en native.rs (1159 líneas).
