# Grafito 0.54 — jerarquía y reglas verificables Vulkan/KMS

**Autor: Eddi Andreé Salazar Matos · Auditoría del 26-12-2026.** No es una certificación de estabilidad. 0.53.1 sigue instalada; esta rama de investigación no modifica A: ni el kernel. Solo una prueba reproducible puede cerrar cada regla. No confundir un test de laboratorio con una prueba física.

## 1. Jerarquía de responsabilidad

```
H0 supervisor/recuperación: seatd, permisos, rollback, watchdog
    ↓ contrato de sesión y propiedad de FD
H1 salida: DRM/KMS, output, pageflip, estado y restauración
    ↓ contrato de buffer/presentación
H2 backend Vulkan: capacidades, importación, fences, GPU, caché y memoria
    ↓ contrato de imagen/capa/daño
H3 planificador de cuadros: admisión, plazo, evento y telemetría por salida
    ↓ contrato de superficie y entrada
H4 adaptadores de cliente: Wayland, XWayland, teclado/ratón, protocolos
    ↓ eventos tipados de ventana y escritorio
H5 core/política: foco, workspace, ventanas, composición lógica
    ↓ comandos públicos acotados
H6 shell/servicios: panel, dock, sonido, notificación, captura explícita
H7 apariencia: Ónix/Eclipse, wallpaper y animación opcional
```

**Dependencias por contrato, no por acceso a globales.** H5 es portable: define política y contratos de arriba, pero no importa backend Linux ni ejecuta ioctls. El coordinador H3 implementa inversión de dependencias con interfaces; H1/H2 no deben conocer UI, juego ni reglas de escritorio. Las flechas describen el flujo operativo, no un `use` Rust circular. Cada módulo conserva propietario de recurso, límites, error y reversión. No mover archivos masivamente antes de probar. Orden de migración: extraer interfaz pura → test del contrato → adaptar implementación vieja → comparar mismos cuadros → cambiar ruta → retirar código duplicado.

Prioridades vinculantes: **P0** seguridad/propiedad/recuperación; **P1** latencia, rendimiento y medición; **P2** compatibilidad y UX; **P3** estética. Ningún ahorro justifica violar P0. Si una regla depende de otra, aprobar la inferior primero. Las pruebas de la versión 0.53.1 son línea base, no autorización genérica.

## 2. Evidencia física inicial (RTX 3060, 0.53.1)

Dying Light 2: captura 1920×1080, MangoHUD 60 FPS / 16.7 ms, mínimo 6.1 y máximo 35.3 ms, GPU 86 %, GPU 70 °C / 139 W, CPU 53 % / 84 °C, RAM 11.6 GiB, VRAM 4.9 GiB. Una captura no prueba cap, throttle, causa ni 1% low. Medir juego y compositor por separado.

Sesión 732.388 s: 34 365 flips, 33 057 intervalos activos, 68.81 FPS activos del compositor, p50 13 ms, p95 26 ms, 2 541 tardíos (7.69 %) y 1 307 huecos lentos/idle excluidos de esa métrica. 74.973 Hz = 13.338 ms por refresco. Ventanas fullscreen ~61 flips/s y aproximadamente un quinto intervalos tardíos; 60 FPS sobre 75 Hz puede producir cadencia 13/26 ms, no diagnosticar por sí sola un cuello. 8/8 preflights de scanout, ruta real **inactiva**. 8 102/8 330 cuadros fullscreen omitieron el fondo. Fence host media 2.986 ms, redraw media 3.083 ms y KMS commit 8.542 ms: suma nominal 11.625 ms (no medir por suma de percentiles ni inferir GPU pura). 1 595 intentos DMA diferidos, 2 300 subidas de atlas, 19 077 120 000 bytes acumulados, 2 298 822 540 bytes de malla; no es memoria residente. PSS final ~134.6 MiB, CPU final 6 % no mide saturación por hilo. [Evidencia filtrada](../evidencias/grafito-auditoria-vulkan-2026-12-26/metal-0531-metricas.txt).

**Hipótesis ordenadas:** (1) reintentos de DMA/fences y presentación bloqueante, (2) cadencia 60↔75 Hz, (3) atlas SHM completo en cambios, (4) trabajo CPU por evento/IPC y memoria, (5) GPU/driver y carga del juego. No afirmar causa sin A/B misma escena y cap. Optimización segura inicial: eliminar espera redundante tras poll ya bloqueante, añadir contadores de fase y retirar importaciones débiles únicamente después de finalización de fence.

## 3. Qué copiar como patrón de Hyprland (no implementar su código)

- [Renderer](https://github.com/hyprwm/Hyprland/blob/main/src/render/Renderer.cpp): escena, daño y recursos separados de presentación. Sus rutas OpenGL no son prueba de que Vulkan tenga que ser más lento.
- [MonitorFrameScheduler](https://github.com/hyprwm/Hyprland/blob/main/src/output/MonitorFrameScheduler.cpp): eventos por monitor, plazos, render y commit separados, fallback; aplicar principio independiente en Rust.
- [OutputCommitCoordinator](https://github.com/hyprwm/Hyprland/blob/main/src/output/OutputCommitCoordinator.cpp): identidad de commit y daño/rollback; no presentar dos operaciones conflictivas.
- [Monitor.hpp](https://github.com/hyprwm/Hyprland/blob/main/src/output/Monitor.hpp): categorías explícitas para bloquear scanout por ventana, composición, captura, color, overlays, DMA, cursor. No activar solo por TEST_ONLY.
- [Aquamarine](https://github.com/hyprwm/aquamarine): backend agnóstico de API, DRM/Wayland; [historial](https://github.com/hyprwm/aquamarine/releases) evidencia que pageflip/coalescing/driver maduraron por iteraciones. Referencia, no nueva dependencia.
- Contratos técnicos: [Khronos sincronización](https://docs.vulkan.org/spec/latest/chapters/synchronization.html), [memoria externa](https://docs.vulkan.org/guide/latest/extensions/external.html), [espera GPU](https://docs.vulkan.org/samples/latest/samples/performance/wait_idle/README.html), [modificadores DRM](https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_image_drm_format_modifier.html), [Linux DRM/KMS](https://docs.kernel.org/gpu/drm-kms.html). Capacidad negociada y resultado real, no transferir caps Windows a Linux.

## 4. Grupos de impacto SUPER GRAFO

Cinco planes persistentes `grafito054-presentacion`, `grafito054-buffers`, `grafito054-entrada`, `grafito054-recuperacion`, `grafito054-escritorio`; 22 grupos de impacto, 45 apariciones de archivos con intersecciones entre planes. [Índice y JSON](../evidencias/grafito-auditoria-vulkan-2026-12-26/grupos-listar.json). El mapa léxico no prueba dependencias dinámicas/ABI/ejecución. Marcar aplicado o verificado solo con huella actual, commit, prueba y evidencia; una huella cambiante invalida la marca. Mantener documentación de flujo complementaria. Verificación inicial: todos los grupos pendientes de esta auditoría.

## 5. Contratos por módulo

Cada fila corresponde al [registro JSON](GRAFITO-054-REGLAS-VULKAN-KMS.json). Todas empiezan `pendiente` para esta ronda; la implementación previa puede cubrir partes, pero no cerrar el gate completo. Pruebas unitarias/fault injection no equivalen a metal.


### MET — Medición, evidencia y aceptación

Responsables: `kms-lab/src/direct_present.rs`, `kms-lab/src/telemetry.rs`, `kms-lab/src/vulkan_bridge.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| MET-01 | P1 | Distinguir FPS del juego, callbacks Wayland, submit Vulkan y flips KMS completados. | MangoHUD y contador KMS separados en la misma escena, 60 s. |
| MET-02 | P1 | Registrar todos los intervalos en escena activa, incluidos superiores a tres periodos; separar idle y descartes. | Traza sintética 13/26/120 ms conserva el pico y p99. |
| MET-03 | P1 | Usar frecuencia nativa 74973 mHz, no redondeo como prueba de rendimiento. | Comparar EDID/mode y presupuesto 13.338 ms. |
| MET-04 | P1 | Anotar driver, kernel, resolución, límite FPS, VSync, Proton y escena de juego. | Metadatos pareados completos para Grafito y Hyprland. |
| MET-05 | P1 | Medir p50/p95/p99, 1% low del juego, peor intervalo y porcentaje de misses. | Misma escena 3 rondas de 60 s, informe por subsistema. |
| MET-06 | P1 | Desglosar CPU de compositor/procesos/hilos; GPU fence wall no equivale a ejecución GPU. | PSS, utilización por hilo y timestamps GPU si soportados. |
| MET-07 | P1 | Medir PSI CPU/memoria/I/O, OOM, VRAM, clocks y temperatura sin modificar límites. | Muestreo acotado, fecha y fuente real; sin lectura de teclas. |
| MET-08 | P1 | Evitar logs por cuadro y capturas durante benchmark de rendimiento. | Histograma fijo y ventana de 5 s, memoria estable. |
| MET-09 | P1 | Separar fullscreen opaco, ventanas mixtas, idle y cambios de workspace. | Contadores por ruta y transiciones explícitas. |
| MET-10 | P0 | No promocionar QEMU/software a garantía física ni inferir causa por una captura. | Informe distingue prueba, hipótesis y pendiente en metal. |

### SCH — Planificador por salida y presupuesto

Responsables: `kms-lab/src/direct_present.rs`, `kms-lab/src/vulkan_bridge.rs`, `wayland-lab/src/native.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| SCH-01 | P1 | Un planificador por salida gobernado por daño, eventos y plazo de presentación. | Idle sin bucle ocupado; al despertar produce cuadro una sola vez. |
| SCH-02 | P1 | No dormir otra vez después del poll que ya esperó actividad. | Prueba determinista de clasificación de espera, mantener chequeo seat. |
| SCH-03 | P1 | Acotar frames en vuelo y no apilar trabajo inútil si existe flip pendiente. | Cola de 2 o 3 según prueba; nunca overwrite de buffer visible. |
| SCH-04 | P0 | Serializar commit/modo/salida por identidad de transacción y aceptar solo completions coincidentes. | Eventos fuera de orden, EBUSY, modeset y disconnect simulados. |
| SCH-05 | P1 | Conservar daño si el commit falla o el frame queda diferido. | Inyección de commit rechazado, redibujo posterior exacto. |
| SCH-06 | P1 | Coalescer input/Wayland y notificaciones sin perder último estado. | Ráfaga 1000 Hz con 75 Hz; contar coalescing y pérdidas. |
| SCH-07 | P1 | Separar plazos de composición, submit, fence y commit; no asumir que FPS del bucle es visible. | Histogramas de fases y ventanas de 5 s. |
| SCH-08 | P1 | Añadir wake FD para IPC y resultados de workers sin esperar el timeout de 40 ms. | P95 de aviso y launcher bajo desktop inmóvil. |
| SCH-09 | P1 | No transformar el objetivo 75 Hz en límite forzado del juego; probar 60 contra 74.973 temporalmente. | A/B mismo cap; conservar preferencia y volver al modo original. |
| SCH-10 | P0 | El planificador debe seguir respondiendo a revocación del seat durante espera o fallo. | SYN_DROPPED, revoke y timeout mientras GPU ocupada. |

### SYNC — Sincronización Vulkan y propiedad

Responsables: `kms-lab/src/vulkan_bridge.rs`, `kms-lab/src/dma_client.rs`, `kms-lab/src/client_overlay.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| SYNC-01 | P0 | Definir estados de buffer Rust: libre, renderizando, GPU-listo, flip-pendiente, visible, retirado. | Transiciones válidas exhaustivas y doble release rechazado. |
| SYNC-02 | P0 | No reutilizar memoria ni descriptor hasta confirmar fin de GPU y propiedad KMS, según recurso. | Fence retrasado y buffer visible protegido. |
| SYNC-03 | P0 | No descartar acquire fence ni afirmar explicit sync si el protocolo, Vulkan y DRM no se negociaron. | Probar flags/propiedad IN_FENCE_FD y OUT_FENCE_PTR reales, fallback coherente. |
| SYNC-04 | P0 | Cada FD importado/exportado posee un dueño; cerrar exactamente una vez y tratar sync fd -1 solo conforme contrato. | Fixtures duplicados, fd invalido, import fallida y leak /proc/fd. |
| SYNC-05 | P0 | Mantener barriers, layouts y queue ownership válidos para buffers externos y entre APIs. | Validation layers y fixture Vulkan con import no compatible. |
| SYNC-06 | P0 | Distinguir Ready, Pending y Invalid; no reintentar indefinidamente un error permanente. | Fence jamás señalado, fd inválido y cliente desconectado sin congelar escritorio. |
| SYNC-07 | P0 | Liberar cliente únicamente cuando el buffer dejó de estar referenciado por GPU/KMS; callback no equivale a release. | Cliente adversarial reutiliza buffer temprano; comprobar last-good. |
| SYNC-08 | P1 | Evitar vkDeviceWaitIdle/vkQueueWaitIdle en camino caliente; esperar fence del recurso necesario. | Contador de calls; cero espera global en escena estable. |
| SYNC-09 | P0 | Timeout de fence no equivale a destrucción segura; watchdog externo y recuperación controlada. | Inyección device lost/timeout, regreso consola y ninguna destrucción en vuelo. |
| SYNC-10 | P1 | Evaluar explicit sync y timeline solo por capacidad de dispositivo y driver; no forzar en configuraciones no verificadas. | Matriz RTX/virtio y sin extensión; camino alternativo funcional. |

### DMA — Importaciones DMA-BUF y memoria

Responsables: `kms-lab/src/dma_client.rs`, `kms-lab/src/modifier_blob.rs`, `kms-lab/src/gbm_path.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| DMA-01 | P0 | Validar formato, modifier, planes, pitch, offset, dimensiones y aritmética antes de importar. | Fuzz de descriptor malformed, overflow, formatos rechazados. |
| DMA-02 | P0 | Acotar cache por número de importaciones y bytes; registrar high-water; importados no son VRAM exclusiva. | 48/256 MiB actual documentado; carga 100 ventanas sin crecer fuera de límite. |
| DMA-03 | P1 | Depurar importaciones débiles caducadas solo en frontera segura tras fence completado. | Cerrar app GPU sin crear otra; contador cae; no release prematuro. |
| DMA-04 | P1 | Reutilizar importaciones y descriptores válidos por identidad; no importar otra vez cada commit. | Serie 100 commits mismo buffer, una importación si identidad válida. |
| DMA-05 | P0 | No tratar preflight TEST_ONLY como scanout activo ni DMA import como garantía de GPU acceleration. | Métrica separa preflight, commit, present y fallback. |
| DMA-06 | P1 | Cachear sync-file pendiente por versión de buffer y esperar de forma acotada, no reexportar en loop. | Conteo FD y wakeups en fence retrasado, último frente preservado. |
| DMA-07 | P1 | Minimizar transferencia CPU↔GPU, nunca leer GPU de forma continua para resolver una UI. | Contador readback=0 salvo solicitud explícita de captura. |
| DMA-08 | P0 | No confundir memoria compartida, PSS, RSS, bytes importados y VRAM. | Informe etiqueta unidades y métricas independientes. |
| DMA-09 | P0 | Cerrar FD y destruir recursos en orden inverso, sin UID ni PID ajeno. | Test error de cada paso de importación, kill de cliente y reentrada. |

### DMG — Daño, composición y cachés

Responsables: `wayland-lab/src/native.rs`, `kms-lab/src/client_overlay.rs`, `kms-lab/src/prisma_render.rs`, `kms-lab/src/wallpaper.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| DMG-01 | P1 | No redibujar fondo detrás de único cliente fullscreen opaco, con overlay/captura/alpha como veto. | Equivalencia de píxeles exacta y contador skips. |
| DMG-02 | P1 | Separar generación de atlas principal y layer de notificaciones; evitar invalidación cruzada. | 100 commits DMA y 10 toasts, atlas no relacionado estable. |
| DMG-03 | P1 | Registrar región dañada antigua+nueva al mover/cerrar y subir solo rectángulos válidos. | SHA/píxel exacto frente a render full y fallback si daño ambiguo. |
| DMG-04 | P0 | Conservar composición ordenada y alpha premultiplicado; no tratar todo SHM como rectángulo opaco. | Ventana semitransparente sobre DMA, subsuperficie, notificación y sombra. |
| DMG-05 | P1 | Mantener cache de cursor por framebuffer, invalidar cuando cambie base o forma. | Cursor igual cero bytes; desplazamiento/foco correctos. |
| DMG-06 | P1 | Reusar pipelines, descriptores y texturas; evitar recreación por cada cambio cosmético. | Contador recreaciones y high-water durante 10 alertas/popups. |
| DMG-07 | P1 | Acotar buffers de malla y reservar según medición real, no crecimiento sin límite. | Test estrés con 12/24 ventanas y medir máximo de vértices. |
| DMG-08 | P1 | Cargar fondo una sola vez y descartar CPU/staging cuando GPU confirma, sin nueva lectura por flip. | Test wallpaper upload una vez y recuperación tras cambio. |
| DMG-09 | P2 | Aplicar blur/reflejo solo a regiones visibles y fallback mate/movimiento reducido. | A/B píxeles y cuadro, no global blur mientras juego cubre pantalla. |
| DMG-10 | P1 | Medir bytes acumulados de atlas y mallas, distinguir flujo de memoria de consumo residente. | Sesión pareada; reducir ancho de banda sin romper píxeles. |

### KMS — DRM/KMS, pageflip y scanout

Responsables: `kms-lab/src/direct_present.rs`, `kms-lab/src/vulkan_bridge.rs`, `kms-lab/src/main.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| KMS-01 | P0 | Comprobar connector, CRTC, primary plane, modo y formatos en seat propio. | TEST_ONLY con driver real y barrera de salida segura. |
| KMS-02 | P0 | No aceptar modos no anunciados ni redondear refresh en lógica; mantener modo conocido de recuperación. | Hotplug/EDID cambiado y rollback al modo válido. |
| KMS-03 | P0 | Atomic commit coherente por transacción; no editar múltiples CRTC a ciegas ni repetir en EBUSY. | Prueba commit rechazado, identidad y estado pendiente. |
| KMS-04 | P0 | Retener framebuffer visible hasta confirmar pageflip; no inferir tras submit. | Guardia de buffers activos y evento de finalización. |
| KMS-05 | P1 | Separar atomic blocking/GETCRTC/GETPLANE y medir; evaluar nonblocking solo con eventos/fences y fallback probado. | No cambiar sincronización de producción sin A/B y rollback. |
| KMS-06 | P1 | Admitir direct scanout solo con candidato fullscreen exacto y compatible con modo/transform/alpha/color. | Matriz de veto: overlay, cursor software, espejo, captura, lock, popup. |
| KMS-07 | P0 | Revocar scanout al aparecer notificación, panel, captura, cursor incompatible o fallo; volver composición. | Alt-tab, alerta, screenshot, cambio de modo y juego cierran sin flash. |
| KMS-08 | P1 | Registrar motivo de bloqueo de scanout y estado real; preflight aprobado no activa ruta. | 8/8 actual TEST_ONLY registrado como candidato, no activo. |
| KMS-09 | P0 | Cambios de output/VT/suspend requieren reconsultar objetos, no reutilizar handles viejos. | Prueba físico con rollback o salida controlada. |
| KMS-10 | P2 | Hardware cursor y VRR/tearing son optimizaciones opcionales, no asumir soporte. | Probar propiedades, cursor fallback y no tearing accidental. |

### REC — Recuperación, revocación y aislamiento

Responsables: `kms-lab/src/seat.rs`, `kms-lab/seat-supervisor.sh`, `kms-lab/src/direct_present.rs`, `wayland-lab/src/close_worker.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| REC-01 | P0 | Fail closed en el límite seatd: no root persistente, no montar sesión ajena, no capabilities adicionales. | Prueba uid1000 y bloqueo de doble sesión. |
| REC-02 | P0 | No tocar EFI/datos/genérico durante iteración de escritorio ni preservar hashes falsos. | Comparación completa imagen y rollback verificados. |
| REC-03 | P0 | Modelar Active, Suspending, Inactive, Reacquire o salida controlada explícita. | VT/suspend físico, reapertura de FD y sin eventos fantasma. |
| REC-04 | P0 | Watchdog externo con heartbeat y política de salida/recovery acotada; GPU hung no debe colgar consola. | Inyección device-lost, kill y recuperación. |
| REC-05 | P0 | Fallo de un periférico libera solo su estado y no mata el compositor. | Desconectar teclado/ratón durante tecla pulsada. |
| REC-06 | P0 | Propiedad de procesos y FDs explícita; terminar/reap solo hijos propios, no kill por nombre global. | Crash XWayland/daemon, procesos externos intactos. |
| REC-07 | P0 | Limitar clientes, superficies, memoria, trabajos pendientes y tiempo de dispatch; no confiar en mismo UID. | Flood de conexiones, memoria estable, input/seat responde. |
| REC-08 | P0 | No guardar texto de portapapeles, títulos privados o input crudo en telemetría; redacción por diseño. | Revisión de log con fixture secreto que no sale. |
| REC-09 | P1 | Registrar causas y último estado seguro con límites de tamaño, sin sobrescribir evidencia de fallo. | Crash y siguiente arranque conservan informe anterior. |
| REC-10 | P0 | Mantener 0.50 estable + rollback de 0.52 y rescate Hyprland hasta gates físicos. | Arranque E 1/2/9 y recuperación probados, autorización antes de instalar. |

### INPUT — Entrada, foco y ventanas

Responsables: `kms-lab/src/native_input.rs`, `kms-lab/src/shortcut_map.rs`, `wayland-lab/src/native.rs`, `wayland-lab/src/lib.rs`, `wayland-lab/src/x11.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| INPUT-01 | P0 | Conservar raw relative antes de clamp para juegos, respetar lock/confine y liberar al perder foco. | Prueba relative mouse, cambio workspace y juego real. |
| INPUT-02 | P0 | Reconciliar estado por dispositivo al SYN_DROPPED, unplug o revoke; no teclas pegadas. | Test multi-device y tecla retenida sin fantasma. |
| INPUT-03 | P1 | Usar timestamps monotónicos de evdev y secuencia hasta presentación; no inferir latencia por FPS. | P50/p95/p99 hardware→dispatch→present sin registrar contenido. |
| INPUT-04 | P1 | Coalescer drag/resize por frame, configurar solo ventanas con geometría cambiada. | 1000 Hz y 12 ventanas, no escritura de disco por evento. |
| INPUT-05 | P1 | Evitar status file síncrono caliente; publicar eventos acotados o worker. | Contador I/O durante drag, latencia comparada. |
| INPUT-06 | P0 | Unificar focus policy + teclado/puntero real en apertura/cierre/minimización y fullscreen. | Nuevo app, transient, Alt+Tab, hidden workspace y X11. |
| INPUT-07 | P1 | Distinguir app identity, PID y ventana; IPC tipado con respuesta y límites. | Múltiples instancias, dock refleja estado no icono pintado. |
| INPUT-08 | P1 | Soportar rueda high-res y deduplicar eventos legacy, teclado configurable y repeat. | ratón high-res, touchpad, NumLock, distribución ES y compose. |
| INPUT-09 | P2 | Modelar atajos por contexto sin interferir con texto/IME o juego fullscreen; rescate siempre accesible. | Ctrl+V, Super+S, Super+NumPad y keyboard inhibit. |
| INPUT-10 | P1 | Separar estado lógico del workspace de estado compositor y de protocolo; no acceso cruzado no intencional. | Test switch, mover ventana, transient y focus restaurado. |

### WAY — Protocolos y compatibilidad

Responsables: `wayland-lab/src/lib.rs`, `wayland-lab/src/native.rs`, `wayland-lab/src/x11.rs`, `wayland-lab/src/xauth.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| WAY-01 | P0 | Implementar árbol Wayland de subsurfaces/popup, no descartar xdg_popup de menú de forma silenciosa. | Menú GTK, Brave contextual, tooltip, Escape y parent death. |
| WAY-02 | P0 | Recortar y componer jerarquía, offsets, alpha, transform y escala correctamente; no anunciar lo no soportado. | Fixture child alpha, popup sobre DMA, viewporter y rotación. |
| WAY-03 | P1 | Frame callbacks solo a superficies compuestas o explícitamente throttled; distinguir present y release. | Cliente oculto/minimizado, buffer no dibujado y frame callback medido. |
| WAY-04 | P1 | Añadir xdg-activation, presentación timing, viewporter y fractional-scale por dependencias y con pruebas. | Focus token válido, refresh real, scale 1.25; rechazo de token falso. |
| WAY-05 | P2 | Añadir XDG output y multi-monitor después de ownership de salida sólido. | Hotplug, transferir ventana, escalas y rollback. |
| WAY-06 | P1 | XWayland privado, Xauthority correcto, no -ac ni TCP; reinicio si hijo propio falla. | Wrong cookie denegada, test Xlib y Wayland persiste. |
| WAY-07 | P1 | No asumir DRI3/Present disponibles como aceleración real; verificar import y ruta activa por aplicación. | Steam, Brave y Dying Light 2 físico, GPU real y modo software identificado. |
| WAY-08 | P2 | Portales de archivos, captura, accesibilidad y texto/IME solo con contrato real, no bypass de permiso. | File picker, drag URI, Compose y permiso screencopy con evidencia. |
| WAY-09 | P0 | No permitir popup/override-redirect robar input o dibujar fuera de bounds. | Ventana maliciosa y notificación overlay con foco estable. |

### UI — Servicios y escritorio

Responsables: `kms-lab/src/native_app.rs`, `wayland-lab/native-editor.py`, `wayland-lab/src/capture_clipboard.rs`, `kms-lab/src/capture.rs`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| UI-01 | P1 | Preservar captura exacta image/png, publicar propietario nuevo tras éxito y conservar anterior al cancelar. | Dos imágenes repetidas, pegado real Brave y X11, archivo desvinculado. |
| UI-02 | P1 | Pasar compresión/escritura de captura a worker acotado tras readback explícito; nunca en idle. | Medir pico de frame con captura 4K; no fuga y UI responde. |
| UI-03 | P2 | Captura regional: estado modal, Escape, selección única, crop GPU y restaurar focus. | Geometría 5/5 ya prototipo; prueba overlay excluido y PNG exacto pendiente. |
| UI-04 | P0 | Acotar transferencias X11 INCR y Wayland FD, timeouts y owner version; no bucle colgado. | Clipboard reader que nunca lee, XWayland restart, imagen grande/cancelación. |
| UI-05 | P1 | Notificaciones reales D-Bus y layer-shell con alpha y límites, no robar teclado a juego. | Mako render, dismiss, click y toast sobre fullscreen sin freeze. |
| UI-06 | P2 | Historial/DND y acciones de notificación reales, sin guardar contenido sin opción explícita. | Mako lifecycle y UI que no inventa estados. |
| UI-07 | P1 | Servicios PipeWire y Mako supervisados: fallo, recuperación acotada y estado visible; no loop de reinicio. | Crash/restart con juego, no audio físico cambiado en VM. |
| UI-08 | P0 | 500% solo confirmación manual, nunca default, advertencia y estado real; no afirmar HRTF sin validación. | Null sink 500/mute/restore y botón GTK, metal a nivel prudente. |
| UI-09 | P2 | Panel de configuración refleja modo/ganancia/sensibilidad/estilo real y guarda atómicamente. | Primer arranque, cambio, reinicio, fallo de lectura y valores inválidos. |
| UI-10 | P3 | Estética Ónix/Eclipse y fondo decorativo no deben bloquear entrada ni forzar render cada cuadro. | Comparar modo mate/efectos con escena idéntica. |

### REL — Integración, configuración y liberación

Responsables: `kms-lab/seat-supervisor.sh`, `kms-lab/src/main.rs`, `wayland-lab/native-editor.py`.

| ID | Prioridad | Regla obligatoria | Puerta de aceptación |
|---|---|---|---|
| REL-01 | P0 | Separar core portable de adaptadores Wayland, KMS, Vulkan, servicios y UI; dependencias solo hacia contratos inferiores. | Mapa SUPER GRAFO y reglas de crates, no ciclos nuevos. |
| REL-02 | P0 | Toda regla requiere propietario de módulo, test, evidencia y rollback; estado pendiente hasta prueba. | Validador de checklist y huellas de grupos, no marcar por intuición. |
| REL-03 | P0 | No mezclar código fuente con binarios candidatos ni reemplazar estable al compilar; SHA por artefacto. | Verificación reproducible EROFS y comparación de contenido. |
| REL-04 | P0 | Script Linux ejecutable debe tener LF, shebang real e invocación directa verificada. | Guardia CRLF + prueba direct entrypoint; no esconder fallo con python script.py. |
| REL-05 | P1 | Pruebas unitarias, integración aislada QEMU y metal son gates distintos; ejecutar sin XWayland también. | Compilación locked, tests y evidencia de ruta real. |
| REL-06 | P1 | Mantener hardware profile por vendor/device/driver/kernel/output, sin trasplantar Windows caps a Linux. | Invalidar cache al cambiar versión y fallback seguro. |
| REL-07 | P0 | No tocar reloj GPU, gobernador CPU, kernel, cgroups o OOM para maquillar rendimiento sin evidencia y autorización. | Informe antes/después y rollback independiente. |
| REL-08 | P1 | Solo promover cuando misma escena no empeora p95/p99, estabilidad, input, VRAM/RAM y recuperación. | Tres rondas pareadas, sin diferencias ocultas en cap o modo. |
| REL-09 | P1 | No publicar datos de sesión, repos privados o binarios sin autorización; commits locales separados. | git diff --check, estado limpio y evidencia reducida. |
| REL-10 | P2 | Limpiar staging regenerable tras validar salida; preservar solo candidato y respaldos necesarios. | Registro SHA y lista exacta, libre en disco comprobado. |

## 6. Orden real de entrega

1. Cerrar evidencia y tests de la espera redundante, límites del bucle y poda segura de imports; no cambiar la ruta KMS ni activar scanout todavía.
2. Aislar estados de buffer, error permanente vs pendiente, watchdog y recuperación seat. Probar fallo inducido antes de añadir explicit sync.
3. Hacer planificador de salida y presentación con callbacks/fences correctos; medir 60 vs 74.973 Hz sin forzar.
4. Separar generaciones y daño incremental, alpha y árbol real de superficies; validar equivalencia de píxeles.
5. Probar scanout candidato por separado, con criterios de veto y pérdida de cliente; metal y regreso a composición sin flash.
6. Mejorar entrada y ciclo Wayland (popup/subsuperficie/activación/hotplug) con pruebas de compatibilidad.
7. Servicios (portapapeles, notificaciones, audio) y captura regional después de seguridad/latencia; pulir estética al final.

Puerta de promoción: tests locked, no-XWayland, QEMU aislado sin disco físico/ventanas host, prueba física pareada antes de sustituir estable. No afirmar que 75 FPS están logrados; el usuario decide instalación de un candidato tras nueva verificación.

## Contratos inspirados en BMO: Invoke y Wait

No son syscalls ni sustituyen Linux. Invoke solicita trabajo tipado, valida admision y devuelve identidad o error; Wait observa la conclusion o un evento con plazo, cancelacion y generacion. El propietario del recurso confirma su liberacion. El reloj de un frame no puede autorizar reusar memoria prematuramente. La API y estructura especificas se extraeran por etapas, no se declara implementada por esta lista.

| Regla | Prioridad | Contrato | Gate |
|---|---|---|---|
| BMO-01 | P0 | Invoke tipado: comando, identidad de solicitante, propietario y resultado; no acceso directo al estado ajeno. | Pruebas de solicitudes validas, rechazadas y propietario incorrecto. |
| BMO-02 | P0 | Wait tipado: evento, recurso, plazo monotono y cancelacion; no espera infinita ni polling ocupado. | Timeout, cancelacion y evento correcto sin ciclo ocupado. |
| BMO-03 | P0 | Un Invoke obtiene como maximo una terminacion; un Wait no autoriza reutilizar un recurso GPU antes de su fence y release. | Prueba de duplicado y fence pendiente conserva propietario. |
| BMO-04 | P0 | Cada recurso y solicitud lleva generacion; evento tardio, obsoleto o ajeno no puede completar el Invoke actual. | Prueba de evento viejo con ID reutilizado. |
| BMO-05 | P0 | Errores distinguen transitorio, permanente, revocado y dispositivo perdido; salida segura y ruta de rescate. | Inyeccion de cada error, sin reintento infinito. |
| BMO-06 | P1 | Separar admision, ejecucion y espera; el hilo del seat atiende entrada sin esperar trabajo GPU no relacionado. | Trazas por fase y comparacion de latencia de entrada. |
| BMO-07 | P1 | Colas por salida y cliente acotadas, coalescing de cambios redundantes sin perder transiciones criticas. | Flood y carga mixta con memoria y tiempos acotados. |
| BMO-08 | P1 | La telemetria registra ID, estado y duracion sin payload privado; adaptadores Linux conservan DRM/Wayland/Vulkan. | Correlacion Invoke/Wait/flip y ausencia de datos personales. |

## Carril nativo validado: burocracia al admitir, no al dibujar

La ruta lenta valida y produce una autorizacion temporal ligada a generacion, salida, cliente y capacidades. La ruta rapida consume esa autorizacion, conserva sincronizacion y puede revocarse ante cambios. No es bypass de seguridad ni de Vulkan/Wayland/DRM. Objetivo: cero trabajo grafico innecesario y menos ciclos por frame, medidos en metal.

| Regla | Prioridad | Contrato | Gate |
|---|---|---|---|
| FAST-01 | P0 | Admision lenta valida capacidades, formato, modificador, plano, propietario y fences; crea contrato de carril con generacion. | Contrato valido frente a invalidado por modo/overlay/cliente/seat. |
| FAST-02 | P0 | Revocar carril al cambiar salida, foco, superficie, captura, transformacion, color, cursor incompatible, sync o dispositivo; revalidar antes de continuar. | Cada invalidacion vuelve a composicion sin pantalla negra ni recurso liberado temprano. |
| FAST-03 | P0 | Direct scanout solo si buffer de cliente y KMS coinciden y commit real tiene exito; fallback en el mismo coordinador. | Metal: flip y elegibilidad reales, rechazo seguro y restauracion. |
| FAST-04 | P1 | Un evento valida solo cambios; reutilizar decisiones y recursos validos sin repetir consultas GPU/DRM por frame. | Contadores de consultas por frame y misses de generacion. |
| FAST-05 | P1 | Modo idle sin render ni wake inutil; animacion, entrada, dano y eventos hardware son disparadores acotados. | 60 s reposo: frames y wakeups atribuibles, CPU/ciclos comparados. |
| FAST-06 | P1 | No CPU readback, copia completa o asignacion por frame en carril elegible; no bloquear CPU por GPU salvo deuda real. | Contadores de bytes, asignaciones, esperas y fallbacks en traza. |
| FAST-07 | P1 | Medir ciclos e instrucciones del compositor por frame, wakeups/s, tiempo por hilo, PSS, I/O y p95/p99 del frame del juego. | A/B misma escena, modo, driver, cap, temperatura, carga y duracion; 3 repeticiones. |
| FAST-08 | P1 | No fijar presupuesto de ciclos inventado: establecer linea base y reducirla sin perder estabilidad, fidelidad o respuesta. | Comparar medianas y colas con intervalos; no promover regresiones. |

### Primer prototipo portable (lote B, separado del binario A)

`src/invoke_wait.rs` es un modelo sin alloc, I/O ni unsafe. Admision de un trabajo acotado, identidad serial/generacion/propietario, Wait que observa plazo/cancelacion, terminacion unica, retiro exclusivamente tras confirmacion del propietario. El modelo NO autentica propietarios ni certifica fences: el adaptador debe demostrar ambos y usar reloj monotono real. Todavia no interviene en la ruta KMS. 43/43 pruebas del core (4 nuevas), check no-default-features. [Evidencia](../evidencias/grafito-auditoria-vulkan-2026-12-26/invoke-wait-core.txt). Reglas BMO siguen pendientes de integracion.

### Banco A/B fisico para ciclos CPU y latencia
- Misma RTX 3060, monitor 1920x1080@74973 mHz, kernel, driver, Proton, escena, entrada, cap de juego y opciones graficas; tres rondas por compositor, 60 s cada una tras calentamiento. Registrar si el reloj CPU cambia por temperatura, sin forzar frecuencia.
- Registrar por separado reposo, Brave con video, escritorio con varias ventanas, Dota 2 y Dying Light 2. Evitar capturas durante la ventana de medida.
- En una terminal de la sesion Grafito, localizar PID con `pgrep -x grafito-kms-lab`. Si hay un PID unico y perf esta disponible/permitido, `perf stat -p PID -e cycles,instructions,task-clock,context-switches,cpu-migrations -- sleep 60`. En Hyprland usar su PID, no sumar medidas de otros procesos. No cambiar perf_event_paranoid para obtener numeros; reportar N/D si no disponible.
- El denominador ciclos/frame solo es valido si coincide la misma ventana temporal de ciclos y flips; durante reposo ciclos/s y context switches/s, no dividir por cero. El porcentaje CPU, PSS y bytes acumulados no son equivalentes a ciclos.
- Codigo actual: wait_for_activity() asigna vector de pollfds cada espera y usa timeout de 40 ms para conciliacion/seat; no eliminar ese plazo hasta incluir eventos/timer/seat revocacion en el multiplexor. Siguiente etapa: almacenamiento reutilizable y fuente de wake autenticada, con prueba idle y retiro de dispositivo. No confundirlo con el lote A que solo elimina una espera redundante posterior.

### Lote A: correccion inicial del backend
- Eliminar espera de seat redundante tras poll ya bloqueante, mantener pump(0) y espera acotada del reintento DMA. SCH-02 aplicado.
- Retirar importaciones debiles desaparecidas solamente en frontera de GPU finalizada (propiedad de KMS sigue en el framebuffer propio). DMA-03 aplicado.
- Agregar histogramas acotados por fase y contadores de esperas, no equivale a tiempo GPU puro. SCH-07 parcial, pendiente.
- Compilacion Linux exacta fuente 8429de7916ee700b6cb0a16c8fa4463c42037599b7257e2c49b7947b8d83796c, ELF 0a25a1c08861cfee73d19bac48d4d6eb73b0788380de1d8f5facc60df5b29ce8. 61 tests KMS y 9 Wayland PASS, 10 KMS ignorados; variante sin XWayland compilada. [Pruebas](../evidencias/grafito-auditoria-vulkan-2026-12-26/lote-a-kms-tests.log). El lote B portable no forma parte de este ELF. No instalado en A:; 0.53.1 sigue activa.

QEMU lote A: exit 0, 8 flips virtuales y restauracion, seat liberado; 10 pruebas especiales ejecutadas en guest (10/10), Wayland/XWayland software, notificaciones, clipboard incluida captura, bloqueo/confinamiento puntero, gestor de archivos sobre juego simulado, PipeWire null sink con control 500%, historial privado, fuentes y wallpaper. GRAFITO_PRESENT_PHASES observado; no RTX, DMA cliente real ni FPS de juego comprobados. [Informe QEMU](../evidencias/grafito-auditoria-vulkan-2026-12-26/lote-a-qemu-report.txt).

## Referencias externas contrastadas

[Ver matriz de fuentes primarias, implementacion propia y proximo contrato](GRAFITO-054-REFERENCIAS-EXTERNAS.md).

## Guardian Rust de Grafito (report-only en 0.54)

Separado del renderer, un worker con estado atomico y reloj monotonico, espera aparcada en reposo y plazo diagnostico de 3 s. Informa fase (setup, dispatch, Vulkan, KMS, restore, cleanup) una vez por atasco y progreso cuando se reanuda. No modifica recursos ni ejecuta kills, no sustituye la recuperacion del seat, tampoco garantiza recuperacion de un driver colgado. El watchdog externo y la UI de alerta siguen pendientes.

| Regla | Prioridad | Contrato | Gate |
|---|---|---|---|
| GUARD-01 | P0 | Guardian reporta atasco externo a la ruta del renderer; nunca confirma una operacion que no observo. | Inyeccion de bloqueo, un aviso, estado identificado, nada liberado por timeout. |
| GUARD-02 | P0 | Un fallo cliente se aisla sin cerrar el proceso; un fallo de GPU o KMS entra en rescate, nunca en liberacion especulativa. | Error de cliente y fallo real de driver diferenciados; sesion recuperable. |
| GUARD-03 | P0 | No enviar senales, matar juegos, alterar OOM o relojes solo por consumo; autoridad de recuperacion separada. | Auditoria de llamadas y prueba de sobrecarga sin kill. |
| GUARD-04 | P0 | Un watchdog externo al proceso debe quedar disponible ante bloqueo de driver que impida incluso recuperar o reportar. | Inyeccion de proceso no responsivo y escalamiento con autorizacion de sesion; nunca matar proceso ajeno. |
| GUARD-05 | P1 | El trabajador duerme en reposo y se despierta por cambios de estado o plazo; no sondeo rapido residente. | 60 s idle, contar despertares, ciclos y RSS del worker. |
| GUARD-06 | P1 | Registrar fase, plazo y clase de fallo; avisos deduplicados y progreso cuando se reanuda, sin datos privados. | Inyeccion de atasco y recuperacion; un aviso por episodio. |
| GUARD-07 | P1 | El reloj es monotonico; progreso real renueva plazo, no un heartbeat artificial que oculte bloqueo. | Pruebas de reloj y eventos desordenados. |
| GUARD-08 | P2 | Diagnostico util para usuario en informe y centro de control cuando corresponda; no alerta cosmetica por cada frame. | Simular fallo; aviso y opcion recuperar sin spam. |

## Integracion 0.54 final: lotes B-E

- B: fence pendiente conservado por generacion de escena, espera conjunta Wayland/entrada/fence, timeout de 5 s, ventana invalida minimizada mediante politica existente; conservar frente y proceso. 63 KMS + 9 Wayland + 10 pruebas especiales en QEMU (lote B). No prueba DMA RTX real.
- C: `src/frame_transaction.rs` no_std con identidad, dos slots y estados libres/renderizado/GPU-listo/flip-pendiente/visible. Integrado antes de redraw, despues de fence y tras confirmacion de framebuffer en commit bloqueante. Sin nuevo camino asincrono. 47 pruebas de core.
- D: consulta SYNC_IOC_FILE_INFO con status 0/1/<0 (un fence senalado puede fallar). ABI Linux validada contra headers, 56 bytes, ioctl 0xc0383e04; descriptor memfd ordinario rechazado.
- E: guardian Rust report-only integrado en session, etapas de render/commit/restauracion/limpieza. Worker aparcado, tres pruebas incluyendo atasco real inyectado: un aviso, sin senales ni liberacion, no es watchdog externo. 67 KMS + 9 Wayland + 47 core y variante no-XWayland/no-alloc PASS, ABI Linux validada. Fuente exacta b8954fabb849c4588f1cdb3778c9a01d01fa8cad0cca65f5c048a557abd74d83, ELF 8d21198330e36fae2c7c8f8188d872063b6da6547665bca2555b3e1d8ebda451.
- El modelo no afirma direct scanout, commit no bloqueante, explicit sync Wayland ni recuperacion de un driver totalmente bloqueado. Ensayo RTX y ciclos fisicos pendientes. 132 reglas/14 dominios, 57 P0.

Regresion E QEMU exit 0: 10/10 pruebas especiales, 8 flips virtuales confirmados, `GRAFITO_OUTPUT_TRANSACTIONS completed=8 pending=false front=0`, guardia iniciada y detenida con alarms=0 en todas las sesiones de laboratorio. 133 pruebas de Rust/Linux contando 67 KMS, 9 Wayland, 47 core y 10 guest; ABI C validada por separado. [Informe](../evidencias/grafito-auditoria-vulkan-2026-12-26/lote-e-qemu-report.txt). No prueba que DMA cliente RTX, direct scanout o ciclos fisicos esten verificados.

Imagen Experimental 0.54 exportada y arranque dual QEMU PASS, SHA ba514ff8c5a00236811cab1b945a3187b064bd6bf8233357485d673a59b372b2 (2960510976 bytes). 168890 entradas intactas; solo 3 archivos payload (ELF, supervisor, version); dos directorios admitidos por comparador. Preflight en lectura A: PASS; 0.53.1 respaldo C verificado, 0.50 estable/Hyprland y EFI/datos no modificados. Instalacion pendiente de autorizacion. [Arranque y comparacion](../evidencias/grafito-auditoria-vulkan-2026-12-26/experimental-054-report-boot.txt).

## Seguimiento 0.55

[Microtirones y atlas por region](GRAFITO-055-MICROTIRONES-ATLAS.md): DMG-03, DMG-04, DMG-10, MET-02. Implementacion en laboratorio hasta terminar pruebas.
