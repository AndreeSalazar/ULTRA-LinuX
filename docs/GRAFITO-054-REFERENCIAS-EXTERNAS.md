# Grafito 0.54: referencias externas y contraste con el codigo propio

Autor: Eddi Andreé Salazar Matos. Consulta: 26 de diciembre de 2026.
Base: commit local 7ce5578 (lote A), no instalado en metal. Las referencias externas
son especificaciones o implementaciones de sus autores, no dependencias nuevas
ni codigo copiado. Consultadas en sus ramas publicas; no se afirma una version
exacta del upstream cuando no se ha fijado un commit.

## Matriz comparativa de ingenieria

| Referencia primaria | Patron observado | Grafito hoy y proximo contrato |
|---|---|---|
| [Khronos: sincronizacion CPU/GPU](https://docs.vulkan.org/samples/latest/samples/performance/wait_idle/README.html) | Seguimiento individual de trabajo y recursos por fence, en vez de vaciar toda la GPU. | H2/SYNC: `kms-lab/src/vulkan_bridge.rs:1407` espera de fence en host antes de presentar. Lote A mantiene seguridad. Separar submit, completion, retire; no eliminar espera hasta transferir responsabilidad. |
| [Khronos: memoria y sincronizacion externa](https://docs.vulkan.org/guide/latest/extensions/external.html) | Interop de memoria y primitivas de sincronizacion; acceso coordinado. | H2/DMA: importacion existente, depuracion de entradas debiles en frontera segura (807); falta distinguir espera transitoria, rechazo permanente y dispositivo perdido. |
| [Khronos: barreras eficientes](https://docs.vulkan.org/samples/latest/samples/performance/pipeline_barriers/README.html) | Acotar dependencias reales entre etapas evitando detener trabajo ajeno. | H2/SYNC: inventario de layouts, access masks, queue ownership, stages por recurso. Comparar timestamp GPU y traza, no relajar barreras a ciegas. |
| [Khronos: profiling](https://docs.vulkan.org/guide/latest/profiling.html) | Envio agrupado y medicion con herramientas; evitar sincronizacion global por cuadro. | MET: `GRAFITO_RENDER_PHASES` y `GRAFITO_PRESENT_PHASES` miden tiempos host, no ejecucion GPU. Medir CPU por hilo y GPU por fase en metal. |
| [Linux DRM/KMS](https://docs.kernel.org/gpu/drm-kms.html) y [UAPI](https://docs.kernel.org/gpu/drm-uapi.html) | Atomic nonblocking, eventos de flip, input/output fences cuando disponibles. | H1: `direct_present.rs:252` commit bloqueante, consultas CRTC y plane posteriores. Proximo: evento identificado por salida/generacion, un commit pendiente, confirmacion y rollback. Mantener ruta bloqueante conocida mientras se prueba. |
| [Wayland linux-drm-syncobj (XML espejo)](https://github.com/wayland-mirror/wayland-protocols/blob/main/staging/linux-drm-syncobj/linux-drm-syncobj-v1.xml) | Acquire/release explícitos con puntos de timeline y responsabilidad sobre buffer. | H4: no declarar protocolo hasta implementar su semantica, incluyendo rechazo y release tardio; modelo BMO-Invoke/Wait es interno y no sustituye el protocolo. |
| [Wayland presentation-time (XML espejo)](https://github.com/wayland-mirror/wayland-protocols/blob/main/stable/presentation-time/presentation-time.xml) | Distingue contenido presentado de descartado y reporta instante de presentacion. | H3/H4: ligar feedback al flip efectivo, no al submit o callback; distinguir cuadro descartado de uno presentado. |
| [Wayland linux-dmabuf (XML espejo)](https://github.com/wayland-mirror/wayland-protocols/blob/main/stable/linux-dmabuf/linux-dmabuf-v1.xml) | Formatos/modificadores y feedback negociados; no todos los buffers son aptos. | H2/H4: 12 pares detectados fisicamente en pruebas anteriores; anunciar solo capacidades comprobadas, revisar fallback y feedback por salida. |
| [Smithay DrmCompositor](https://smithay.github.io/smithay/smithay/backend/drm/compositor/index.html) y [DrmOutput](https://smithay.github.io/smithay/src/smithay/backend/drm/output.rs.html) | Candidatura por planos, dano, queue_frame y confirmacion de vblank. | Referencia Rust particularmente cercana: ya se usa Smithay para Wayland, pero el KMS propio tiene doble buffer bloqueante. Conservar separacion backend/politica y no reescribir sin pruebas. |
| [Hyprland scheduler](https://github.com/hyprwm/Hyprland/blob/main/src/output/MonitorFrameScheduler.cpp), [coordinador](https://github.com/hyprwm/Hyprland/blob/main/src/output/OutputCommitCoordinator.cpp) y [monitor](https://github.com/hyprwm/Hyprland/blob/main/src/output/Monitor.hpp) | Planificador y coordinador por salida; condiciones de scanout y revalidacion; dano pendiente. | H1/H3: `wayland-lab/src/native.rs:554` poll de actividad con 40 ms acotado, sin duplicar espera desde lote A; falta integrar eventos del seat, flip y temporizador, no dejar de observar revocacion. |
| [Valve Gamescope](https://github.com/ValveSoftware/gamescope/blob/master/README.md) y [DRMBackend.cpp](https://github.com/ValveSoftware/gamescope/blob/master/src/Backends/DRMBackend.cpp) | Presentacion directa del juego cuando es elegible y composicion Vulkan cuando hace falta; el backend sigue eventos flip. | FAST/H1-H3: `vulkan_bridge.rs:467` y 931 solo TEST_ONLY del buffer cliente; 8/8 preflights reales 0.53.1, ruta activa=false. No confundir preflight con scanout. Aplicar arquitectura propia con revocacion inmediata y fallback. |
| [NVIDIA Nsight Systems](https://developer.nvidia.com/nsight-systems) y [Nsight Graphics](https://developer.nvidia.com/nsight-graphics-features) | Trazas CPU/GPU y actividad de API, sincronizacion y utilizacion por unidad. | MET: opcional en RTX 3060, solo si compatible/instalado, medir bajo la misma escena; no inferir causa por temperatura o FPS instantaneo. No requiere cambiar driver, ISA o reloj. |

El acceso directo a GitLab de Wayland fue bloqueado; se consultaron los XML del
espejo GitHub. El contenido externo se resume, sin trasladar codigo.

## Diagrama objetivo, no implementacion certificada

Cliente Wayland/XWayland -> Invoke (admitir y validar recurso + generacion)
-> coordinador de salida -> [direct scanout elegible | Vulkan compone dano]
-> KMS commit -> Wait (evento de flip asociado + fence/release) -> retiro.

Revalidar al cambiar foco/ventana, transformacion, captura, cursor incompatible,
overlay, color, salida, seat o dispositivo. Un timeout no implica que un buffer
sea libre. El carril directo evita composicion redundante, no autorizaciones.

Orden de implementacion: (1) errores y propiedad, (2) commit/evento
transaccional con recuperacion, (3) acquire/release explicito, (4) habilitar
direct scanout solo en caso simple, (5) damage/atlas parcial y medicion,
(6) ampliar elegibilidad por planos, cursores y overlays. El objetivo es ciclos
bajos en reposo y juego, con mejora medida. No afirmar menor CPU que Hyprland
hasta A/B fisico; los 80 tests Linux del lote A son evidencia de laboratorio.

La UAPI [sync_file.h](https://github.com/torvalds/linux/blob/master/include/uapi/linux/sync_file.h) y [sync_file.c](https://github.com/torvalds/linux/blob/master/drivers/dma-buf/sync_file.c) aclaran una diferencia crucial: poll solo notifica que se senalo el fence, incluso si termino con error. Grafito consulta status agregado (sin array de detalles) para distinguir pendiente, exito y error; conserva poll para despertar y no agrega una segunda consulta a cada intento. Pendiente de comprobar DMA real en RTX.
