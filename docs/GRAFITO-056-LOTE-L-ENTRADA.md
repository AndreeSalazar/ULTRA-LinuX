# Grafito 0.56 · Lote L · entrada física pendiente

Base: lote K, commit 9ee04ec. Siete fuentes actualizadas, 116 archivos clasificados, sin dependencias nuevas ni hilos residentes. No se instala A: ni cambia driver, frecuencia, GPU, OOM o prioridad de juegos.

## Contratos
- P0 / SCH-06 e INPUT: los informes evdev se acumulan por descriptor hasta SYN_REPORT. Capacidad fija de 256 registros por dispositivo, máximo 32 dispositivos. Un read/timeout partido no entrega media acción; movimiento previo a botón se emite antes del clic, lectura en orden y rueda dentro del informe. SYN_DROPPED u overflow local activa cuarentena y resync EVIOCGKEY; también se descarta el informe incompleto de otros dispositivos sin inventar pulsaciones. No se registran teclas, valores ni contenido.
- P1 / SCH-07/10: servicio de entrada en esperas GPU de 4 ms y poll KMS de eventos solo cuando hay descriptores listos, seat activo, y escena admitida aún no invalidada. Ronda urgente hasta 128 registros total, 32 por dispositivo, cursor round-robin. Si una acción cambia foco/layout o llega un commit que invalida la escena, el camino urgente no sigue leyendo; los registros ya leídos del batch (máximo 31 de cola) se conservan para Prepare, sin pérdida ni doble entrega. Orden por descriptor, no se inventa orden cronológico entre dispositivos.
- Se actualiza foco/posición aceptada por cada informe, se preserva lock/confine/raw relativos y shortcuts. Flush de eventos de entrada de Prepare antes de submit (no espera al flip); servicio pendiente entrega resultados acumulados al cliente antes de confirmación. Sonidos, lanzamiento de apps, lecturas de configuración, capturas y LEDs siguen en Prepare. Salida voluntaria no interrumpe una transacción ambigua; se termina GPU/KMS antes de detener siguiente Prepare.
- P1 / MET-06/08: EVIOCSCLOCKID solicita CLOCK_MONOTONIC solo al descriptor evdev concedido al seat (no cambia el reloj del equipo). Timestamp no negociado, inválido o futuro es no disponible; se mide edad del SYN_REPORT al leer del kernel, una consulta reloj por batch válido. Histograma acumulado y contadores sin contenido, **no confundir con latencia input-to-photon** ni FPS. No se altera la marca temporal de eventos Wayland.
- El camino KMS bloqueante de rescate todavía no despacha durante su ioctl bloqueante; ruta por eventos continúa opcional hasta validar RTX. El gate conservador difiere entrada si escena nueva no está presentada. No hay garantía de máximo 4 ms incluyendo procesamiento de cliente o planificación del SO.

## Evidencia
- 88 pruebas KMS Rust y 10 Wayland, check sin XWayland y release aprobadas; dos bancos Vulkan Lavapipe (fence/timestamps y shader 1920x1080). Tests de nuevo input: informe partido, orden movimiento/clic, cola diferida por gate, round-robin/presupuesto, overflow y cuarentena cruzada, timestamp futuro inválido.
- QEMU TCG Debian 6.12.117, virtio_gpu, 2 vCPU/1 GiB, sin red ni discos físicos; 8/8 bloqueantes, 128/128 eventos exactos y restauración seatd. Observer confirmado al final; no hubo timeout KMS virtual, no prueba de input durante espera KMS física.
- Prueba real de cliente Wayland lock y confine: movimiento relativo recibido en el wire ANTES del modelo de confirmación del cuadro, cursor absoluto congelado, raw antes de clamp, gate de escena inválida difiere otro informe hasta Prepare y foco liberado correctamente. Banco usa input_event sintéticos por socketpair en huésped; no mide latencia física. Prueba K de 3 transacciones de buffers/callbacks también aprobada.
- Prueba adicional del kernel **uinput**: dispositivo creado solamente dentro del QEMU, test UID1000 con caps cero, fd virtual read-only y nofollow. EVIOCSCLOCKID real exitoso; 3 SYN_REPORT / 9 registros, 5 eventos lógicos ordenados, 3 muestras de edad kernel, ninguna inválida. Resultado del banco virtual, no un ratón físico ni benchmark de juego. La prueba destruye únicamente su propio dispositivo en el guest.

## Siguiente
1. Mailbox/slots reales con recursos independientes por cuadro y retiro verificable; no confundir el modelo portable con triple buffering activo.
2. Sync explícita y presentación directa del cliente: hold hasta retiro real, cursor/overlay/captura y fallback. Hoy bypass de cliente sigue TEST_ONLY.
3. RTX: comparar misma escena/config/cap con telemetría de input, CPU/GPU/KMS; verificar juegos, DPI, dispositivos, IRQ/I/O y estabilidad. No atribuir FPS ni temperatura sin prueba.

ELF SHA256 ca18aa1a673795ce82e027590da12718be9f2a9187eb54d3517c54455ef0dd30.
Native tests 923fee5822703a1917bbf8208356e5bf0aa70d021b3d45faadda5550c99c39dd.
Wayland tests 2a5a44a8613a88a062b5a9ad8c823be384152d839cf511f5dafdd1521f419321.
Bundle 71d91b8108642c68d26d02a8fcdc254ddc3e6e4b7c6ca3a6a819c7506ea75156.

Windows: 47 pruebas Python y 23 archivos de recursos aprobados; mapa 116/116 sin duplicados. SUPER GRAFO: cinco planes, 25 grupos pendientes. No se certificó metal.
