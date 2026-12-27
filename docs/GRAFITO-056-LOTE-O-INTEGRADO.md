# Grafito 0.56 · Lote O · banco integrado Vulkan / Wayland / KMS

Base N, 430975c. Seis fuentes modificadas. No se habilita triple en sesión real ni se instala.

- Fases del orquestador: Produce (admisión de Ticket, scene pump sólo tras fence, Vulkan, validación de tile, transferencia a framebuffer, Ready), Discard, Preflight (comprobación Wayland sin cambios antes del ioctl), Submitted (sólo tras aceptación real), Wait (despacho acotado) y Confirmed (sólo tras evento y framebuffer comprobados). No segunda aceptación KMS ni liberación prematura. Mailbox core selecciona newest y retira el viejo visible; Wayland conserva el orden de los callbacks.
- Tres imágenes de 64×64, memorias, staging, pools, fences, queries independientes. Presupuesto estricto agregado de las seis asignaciones de memoria Vulkan 4 MiB, verificado con requisitos del driver antes de cada allocate; no incluye overhead del driver, memoria KMS o atlas. Espera con quantum 4 ms y plazo 2s; atiende seat sin espera activa. El banco CPU-only usa Lavapipe; no es prueba de VRAM física. La muestra RGBA proviene del atlas de un cliente real y recibe un sello por serial; todos los píxeles del tile verificados tras fence, se copia XRGB a cada fila del dumb framebuffer otorgado. Sólo diagnóstico: hay readback CPU deliberado, no pretende ser compositor completo.
- Nuevo argumento --seat-vm-mailbox-integrated sólo en rama QEMU DMI, sesión aislada, seat mediado, nunca en selector E ni supervisor diario. Producción física y rescate bloqueante intactos.
- Pruebas: 89 KMS +10 Wayland; core 69 se conserva fuente exacta y ya se verificó en N; no-X; prueba Vulkan real de cuatro submits y exactitud de píxeles. QEMU sin red/discos, 2 vCPU/2 GiB, kernel Debian 6.12.117 y virtio_gpu, UID1000 sin caps. Banco CPU anterior 8/128/128 presentaciones, 192 producidos, 64 descartados. Nuevo integrado: 12 fences, 8 flips KMS, 4 descartes, 7 producciones sin haber retirado evento anterior, escrituras [4,4,4], 1 callback confirmado por cliente por socket, 1 reprogramado, 98,304 bytes de asignaciones Vulkan; retorno del modo previo y seat, sin errores. El guest no demuestra overlap físico, tiempo lámina real, FPS, ni scanout directo RTX. Regresiones N, K, L pasan.

## Siguiente
Separar responsabilidad de cohortes en módulo para reducir deuda native.rs; integrar recursos Vulkan render reales (no tile), GBM/DMA-BUF compatibles y sync explícita; sólo con gate RTX, comparar doble vs triple opt-in. No activar bypass o cambiar drivers/potencia/reloj a ciegas. 0.55, 0.50 estable y Hyprland rescate intactos.

ELF SHA256 492f28d4ccc5b633cd2bdba1d03412fb846240e0bac3d71f9a5658c1f1c8eb41.
Native tests 700c4b6b3c8e8fa3637ca0983032c030d10ace90bf6dc49f4f70b0610f20c675.
Wayland tests a11c148010948cf7004f8316104aefbe3445bb46b2b26f5b83d234b94da40c47.
Bundle 668c4bf5aea4aac76d1e1e91ce71911609bc26c80159e8607c2c74d968ec0ec6.
Windows: 47 pruebas Python, 23 recursos, 116/116 fuentes verificadas; 5 planes SUPER GRAFO revisados, 25 grupos pendientes.
