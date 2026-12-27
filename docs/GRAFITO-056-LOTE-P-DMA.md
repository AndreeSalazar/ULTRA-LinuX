# Grafito 0.56 · Lote P · separación y menos consultas

Base O: 78002bb. Eddi pide CPU que no se sature y GPU que no deba preguntar continuamente. Burocracia de capacidades una vez por dispositivo; ejecución por contratos, espera de eventos. No saltarse fences, verificación de propiedad ni requisitos específicos de cada importación.

- Adaptador native.rs 1171 → 751 líneas. Nuevo native/cohorts.rs, 246 líneas, propietario único de leases/identidades/callbacks, límite 2 cohortes / 4096 callbacks conservado. Fixture wire aislado native/frame_lease_tests.rs 195 líneas; nombres de test intactos. Mapa H4 actualizado, 118 archivos 9 grupos, sin duplicados.
- Importer almacena propiedades invariantes del dispositivo y no vuelve a solicitar memoria física por cada buffer. Requisitos de imagen y máscara de memoria del fd específico siguen obligatorios. Tablas de pending y deduplicación reservadas una vez para MAX_IMAGES (48). Una única exportación/consulta de sync_file por identidad DMA-BUF por intento, incluye Ready/Pending/Invalid; los estados Ready nunca sobreviven al siguiente intento incluso si la generación no cambia. Fence Pending se conserva sólo según contrato previo de generación. Telemetría separa queries reales y same_attempt_reuses. No se cachea readiness entre intentos; no se aumenta presión GPU a ciegas.
- Contrato de fallo: fd ordinario no puede pasar como DMA-BUF/sync_file; intersección de máscaras validada, error permanente fail closed. El nuevo --seat-vm-dma-fence requiere QEMU/seat/console, no modeset y no se llama en sesión real. Crea DRM dumb 64×64, exporta PRIME fd, verifica identidad GEM importada sin cerrar doble handle, consulta sync_file real, destruye propiedad una vez. No usa CPU mapping ni simula una GPU escribiendo.

## Evidencia
- 69 core Rust, 91 KMS, 10 Wayland; noalloc/no-X; Vulkan software cuatro submits/fences y píxeles exactos.
- Prueba real kernel Linux 6.12.117 QEMU virtio_gpu UID1000 caps cero: 1024 referencias repetidas repartidas en dos intentos, 2 exports y 2 consultas reales, 1022 reutilizaciones dentro de intento. Es reducción de consultas del fixture repetido (512 por una), no medida de FPS ni ahorro garantizado en carga típica. GEM idéntico, cleanup y sin modeset. La fence estaba lista (no había trabajo GPU), no demuestra sincronización pendiente NVIDIA ni importación Vulkan externa.
- QEMU anterior completo y O integrado pasan, 12 fences/8 flips/4 descartes/1 callback, lease y orden de callbacks N, input físico virtual y rutas KMS anterior. Sin GPU física, sin nuevo bypass, sin triple en producción.

Siguiente: sync explícita de adquisición/release bajo fence realmente pendiente (DRM syncobj o extensión Vulkan compatible), medir y mantener recursos por slot de escena completa. Perfil de driver cacheado por dispositivo/época. Sin tocar A: ni 0.55/0.50/rescate.

ELF SHA256 46f7fbe7489963c5f543a03c5333c77820d9d4f3c8a0cc4fe158cdafb0627894.
Native tests 326c790d47cb86710a845005ae5c538bd3ba6b3d546788260b1b72613077108c.
Wayland tests 80b921c67f895e0ec6b1c4dd547644dcae93d880ad19b2675ab222ee74adca92.
Bundle fc4913b58dac47f27225308c667850c0a468f4b5c2e464c017bb537637fc4b50.
Windows: 47 pruebas Python, 23 recursos, 118/118 fuentes verificadas; 5 planes SUPER GRAFO revisados, 25 grupos pendientes.
