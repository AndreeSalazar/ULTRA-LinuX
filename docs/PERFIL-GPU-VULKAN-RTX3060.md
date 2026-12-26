# Perfil GPU: RTX 3060 / 2026-12-26

Inventario consultado directamente con VulkanInfo en Windows; no stress test ni ajustes de driver. RTX 3060 PCI 10de:2504, controlador NVIDIA 610.88, API Vulkan 1.4.341; 12288 MiB físicos según nvidia-smi. 1920x1080, nominal 75 Hz (Windows informa 74). PCIe x16 (estado de reposo Gen2, negociado máximo reportado Gen3; no es prueba de ancho de banda bajo carga).

- Familia 0: 16 colas expuestas de gráficos/cómputo/transferencia; familia 1: 2 de transferencia; familia 2: 8 de cómputo/transferencia. Familias separadas de vídeo y flujo óptico. Cantidades lógicas, no prometen tantos motores físicos simultáneos.
- Semáforos timeline, synchronization2, dynamic rendering, timestamps gráficos/cómputo de 64 bits (período 1 ns anunciado). Heap grande local 11.83 GiB, otro local visible 214 MiB. No asumir reparto idéntico en Linux.
- En Windows las extensiones de memoria/fence/semaphore Win32 aparecen y las de ficheros/descriptores DRM/DMA-BUF no aparecen. No confundir ausencia en Windows con ausencia de capacidad bajo Linux.

Evidencia física ULTRA 0.51: informe final exportado por E experimental; sesión de ~185 s con 11043 intervalos activos, 73.95 FPS activos, p95 13 ms, 146 intervalos tardíos y 80 pausas lentas/inactivas, promedio de pared 60.19 FPS. 11004 cuadros DMA, cero lectura CPU para DMA, 2/2 preflight KMS de cliente aprobados pero direct scanout cliente **no activo**. Duración media host redraw 1.50 ms, espera fence 1.42 ms; no tiempo GPU demostrado. Salida 0/restauración PASS corresponde a la última sesión, no demuestra la causa del cierre Dying Light 2 + Explorer anterior.

## Política experimental pendiente de validar en Linux

Clave por vendor/device, versión driver/API, kernel, modo/monitor, capacidades de colas y formatos/modificadores DRM. Invalidar ante cambio. No reutilizar perfil Windows para Linux. Probar en sesión Linux real:

1. Sonda DRM y Vulkan (formatos/modificadores, importación DMA-BUF, familias/colas, fence/semáforos, timestamp).
2. Registrar tiempos monotónicos: inicio, primera presentación, p50/p95/p99 de frames, lateness, bytes transferidos, GPU timestamps; observar también CPU/VRAM y errores.
3. Comparar mismo monitor 1920x1080@74.973 Hz, mismas escenas Dota 2/Dying Light 2 y alternar Explorer, sesiones frías y calientes; A/B con Hyprland, misma configuración gráfica. FPS compositor no equivale FPS juego.
4. Solo activar direct scanout de cliente tras probar recuperación, sincronización explícita de buffer, cursor y overlays. No forzar colas adicionales sin evidencia de beneficio: primero medir carga/pacing. Fallback estable ante cualquier fallo.
5. Guardar perfil de decisión validado por hardware y driver; diagnóstico pesado manual, comprobaciones mínimas de arranque con rollback. Ninguna política se activa por este inventario.

Ejecución Windows:
`vulkaninfo | python scripts/perfilar_gpu_vulkan.py --stdin --output perfil.json`
En Linux con vulkaninfo disponible, el mismo colector funciona para un dispositivo; exige validar DRM/KMS por separado. No captura UUID ni datos de usuario. El perfil de Windows y último reporte METAL se guardaron bajo evidencias/perfil-gpu-2026-12-26/.
