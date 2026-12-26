# Grafito 0.51 — modo juego y pruebas de rendimiento

Motivación METAL en 0.50: Dying Light abre desde Steam, pero Steam conserva
primer plano, el juego no ocupa la pantalla completa y la cámara no responde
al ratón. MangoHUD fotografiado: 19 FPS / 53.4 ms, GPU 34% y 18 W; lectura y
causa no verificadas. Dota 2 tiene puntero. No modificar límites de memoria ni
temperaturas basándose únicamente en dicha fotografía.

## Candidato XWayland acelerado

0.50 forzaba software, sin GLAMOR/DRI3. 0.51 intenta aceleración bajo demanda
solo cuando el compositor físico ya dispone de formatos DMA-BUF importables.
Conserva autorización por sesión, comprueba DRI3 y Present por socket
autenticado, con plazo acotado fuera del hilo de composición. No publica el
marcador de disponibilidad hasta completar esa negociación. Si falla antes
de abrir Steam, intenta el servidor software anterior. Una aplicación activa
no se mata para reintentar en software. La extensión DRI3 anunciada no equivale
a GLAMOR funcional ni a FPS medidos.

En Ajustes → Pantalla → Juegos XWayland, elegir Automático (GPU) o Software
(rescate). Se guarda en ~/.config/grafito-xwayland-mode; volver a entrar a
Grafito para aplicar. Sin tocar GPU global, credenciales, módulos ni EFI.
Sincronización actual: fences implícitos de lectura DMA-BUF; todavía no se
declara una implementación completa de linux-drm-syncobj.

Referencias técnicas: documentación NVIDIA de GBM y XWayland,
https://download.nvidia.com/XFree86/Linux-x86_64/580.178.04/README/gbm.html ;
arquitectura de sincronización Wayland,
https://wayland.freedesktop.org/docs/book/Architecture.html .

## Entrada y ventanas

- Movimiento relativo antes del clamp de pantalla, deltas físicos y acelerados
  independientes. Wayland relative pointer, pointer constraints lock/confine;
  ocultar cursor bloqueado, liberar captura al cambiar foco/escritorio.
- X11: foco al asociar ventana visible, fullscreen, maximizar, minimizar y
  estado EWMH sincronizados; solicitudes de elevar otras ventanas no deben
  ocultar un juego fullscreen. Aislamiento del espacio activo y foco restaurado.
- Pruebas de protocol wire Wayland lock/confine y dos ventanas Xlib reales en
  laboratorio. El juego concreto debe volver a probarse físicamente.

## Presentación y medición

75 Hz nativos son 13.3 ms entre refrescos. Vulkan importa DMA-BUF compatibles;
si no hay SHM visible evita subir/dibujar el atlas de CPU. Nueva telemetría
acotada: intervalos y flips completados, p95, espera KMS, espera fence/repaint,
bytes de atlas y proporción de cuadros DMA. Distinguir presentación del
compositor de FPS internos del juego.

Para un único buffer fullscreen opaco, tamaño y formato/modificador exactos,
realiza como máximo ocho preflight KMS TEST_ONLY por sesión. Nunca activa
scanout de cliente en 0.51: conservar composición es necesario mientras no
se prueben el ciclo de vida completo del buffer, fences y cursor. El log
GRAFITO_CLIENT_SCANOUT_TEST_ONLY_PASS no significa scanout activo.

Probar el candidato físico independiente desde BusyBox, conservando E 0.50:

    sh /bmo/ULTRA/GRAFITO/daily-051.sh

En Steam, lanzar Dying Light. Comprobar cámara, foco, pantalla completa y
FPS perceptibles. Salir con Super+Shift+M; conservar informe final.
Si se necesita rescate, E sigue abriendo 0.50/Hyprland. No declarar
rendimiento acelerado, direct scanout o compatibilidad final hasta la prueba
física. Evitar repack de EROFS mientras se prueba el candidato de riesgo.

## Resultado reproducible 2026-12-26

55 pruebas KMS y 9 Wayland pasaron en Linux; 6/6 integraciones del banco
QEMU aislado pasaron. Cliente Wayland real: lock/confine, deltas crudos y
acelerados, liberación al cambiar de escritorio y movimiento absoluto
restaurado. Dos clientes Xlib reales: fullscreen, Steam oculto, solicitudes
desde escritorio inactivo rechazadas, retorno al escritorio de origen y
foco restaurado. QEMU 74.99 FPS en 7 intervalos de flips de prueba, p95 13 ms;
no es FPS de Dying Light ni medición de RTX. XWayland QEMU usa software.
Evidencias: evidencias/grafito-051-qemu-2026-12-26/.

Con autorización del usuario se copió 0.51 separado, sin activar daily.sh.
El instalador verificó 0.50 (daily y todos los activos previamente instalados)
y confirmó los SHA de los activos 0.51. Grafito 0.50 sigue en E.
Pendiente: prueba física Steam/Dying Light y ruta XWayland GPU.
