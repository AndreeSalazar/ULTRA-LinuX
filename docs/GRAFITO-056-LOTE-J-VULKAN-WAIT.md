# Grafito 0.56 · Lote J · retiro Vulkan y reloj GPU

Base: lote I, commit 74fccd7. Dos archivos Rust dentro del módulo Vulkan; sin nuevas dependencias, servicios residentes, cambios de driver, instalaciones ni activación de bypass.

## Contratos y jerarquía

Reglas trazadas: SYNC-02, SYNC-06, SCH-03, SCH-07, SCH-10, MET-06, MET-08 y BMO/Guardian; avance parcial, no cierre de gates de metal.
- P0 / BMO Invoke-Wait: grabación y submit separados del retiro. Un único cuadro GPU en vuelo; no reiniciar pool ni reutilizar recursos mientras `submitted` sea verdadero. El dueño del fence es el backend Vulkan; KMS solo recibe un cuadro después del éxito del fence; Wayland conserva su frontera de propiedad.
- P0 / Guardian: espera en driver por tramos de hasta 4 ms, presupuesto monotónico absoluto 2 s, servicio del seat si expira un tramo. No spin si un driver contesta antes. Revocación queda registrada hasta que se retire el trabajo; no se entrega un cuadro después de ella. En error, drenaje excepcional antes de liberar recursos; si no se puede demostrar el drenaje ni device-lost, salida del propio compositor sin destructores ni core dump; recuperación externa queda a cargo del supervisor. No se promete recuperación de un driver colgado.
- P1 / diagnóstico: perfil voluntario con dos timestamps Vulkan y una query pool reutilizada por sesión; solo si la familia de colas tiene bits válidos y periodo/rango suficiente. Consulta sin WAIT después del fence; disponibilidad y rango comprobados. Estadísticas acumuladas (media, p95 y muestras no disponibles), separadas de submit CPU, fence y KMS. No son tiempos del juego ni latencia de entrada. Sin consultas adicionales en modo normal.
- Configuración de laboratorio, en Linux y con reinicio de Grafito:
  `mkdir -p ~/.config; printf '1\n' > ~/.config/grafito-gpu-timestamps`
  Deshabilitar: `printf '0\n' > ~/.config/grafito-gpu-timestamps`. Archivo regular máximo 8 bytes, O_NOFOLLOW, lectura acotada y solo al crear sesión.
- Registros: GRAFITO_VULKAN_WAIT_WINDOW/STATS (timeouts, servicio seat, expiraciones tempranas); GRAFITO_VULKAN_GPU_WINDOW/STATS (GPU compositor, sin capturas). No se registra contenido de ventanas, teclas ni datos del juego.

## Evidencia
- 83 pruebas Rust KMS aprobadas, 11 pruebas de integración ignoradas por defecto; 10 Wayland aprobadas. Build de release y check sin XWayland.
- Lavapipe real: fence inicialmente sin señal, tres TIMEOUT reales, tres servicios seat, luego submit/retirada comprobada. Query timestamps reales disponibles tras fence sin WAIT; prueba de shader completo 1920x1080 aprobada.
- QEMU TCG Debian 6.12.117 virtio_gpu, sin red/discos, seatd UID1000 capabilities 0: 8/8 flips bloqueantes, 128/128 eventos estrictos, 0 rechazos/fallback y restauración/seat release. Esto revalida KMS, no la ruta Vulkan+DRM NVIDIA; secuencia virtual repetida mantiene feedback temporal no verificable.
- No se ha ejecutado en RTX 3060 ni kernel ULTRA físico, no se atribuyen mejoras FPS/temperatura. Las 0.55 instaladas no se modifican.

## Pendiente P0
- No se despachan solicitudes Wayland mientras GPU usa los recursos importados: hace falta retener wl_buffer y callbacks por generación presentada y ampliar el coordinador a mailbox/slots. No llamar a esto pipeline completamente asincrónico.
- Reloj físico: validar secuencia/timestamp en NVIDIA y transformar predicción diagnóstica en política de calendario con capacidad de cancelación; no aplicar predicción si no hay feedback válido.
- Direct scanout real: buffers de cliente retenidos hasta evento confirmado, elegibilidad y fallback, cursor/overlay y screenshot, sincronización explícita. Actualmente TEST_ONLY, composición preservada.

ELF SHA256 a48b0eb8e89588bbc88ca6ec0bc44b173f9dd511afdb82a2a011b67d2fb68065.
Native tests d17d2dc10fda09a61dd0fe4a364b997ce4be3ca4de7c78b335b17aea517b6640.
Bundle 9409643846453d011fa2c43d0cd6e00cfe8e7292a348dd6502ed9b2fe74d48fa.

Verificación Windows: 47 pruebas Python y 23 recursos verificados; mapa de 116 archivos sin duplicados. SUPER GRAFO: cinco planes existentes revisados, 25 grupos pendientes; no se promovieron a verificado sin gate de metal.
