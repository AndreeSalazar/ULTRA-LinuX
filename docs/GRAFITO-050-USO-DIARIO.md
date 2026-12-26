# Grafito 0.50 — uso diario, Steam, archivos y atajos

## Estado

Nueva ruta de Steam/XWayland bajo demanda y autenticada: dock, terminal y URI
piden el servidor local, conservan argumentos y wrapper ULTRA. Una vez iniciado
se conserva durante la sesión (una actualización o Steam en bandeja no debe
cerrarse por falta temporal de ventanas). Sin DISPLAY global, sin deshabilitar
sandbox. QEMU verifica X11 software, no DRI3/GLAMOR ni Steam real en RTX 3060.

ULTRA Archivos: Ctrl+C/X/V, MIME GNOME para corte, URI de copia, soporte de
nombres no UTF-8, intentos parcialmente fallidos conservados, transferencias
fuera del hilo gráfico, sin sobreescribir ni fusionar carpetas. El binario se
instala junto al wrapper. Arrastrar/soltar y pruebas GUI de transferencia
físicas todavía pendientes.

Atajos globales y menú de aplicaciones: nuevas rutas por códigos fijos,
buscador, selección Juegos, apps reales y fallback de iconos inexistentes.
Ver docs/GRAFITO-ATAJOS-GLOBALES.md. Captura selectiva/región, efectos de
Hyprland y ejecución de cada wrapper física pendientes.

Consola: el menú E muestra modos y recuerda escribir e al volver a
BusyBox. Se diseñó una nueva bienvenida cian/violeta y alias E mayúscula
en src/rootfs/etc/profile, validada usando BusyBox en QEMU. La bienvenida
es parte del initramfs incorporado en EFI, no parte de EROFS; requiere
recompilación del kernel/initramfs exacto antes de realizar una instalación
separada. No se cambió EFI en esta ronda.

## Evidencia

- 52 tests KMS (5 integración aparte), 8 tests Wayland, 40 pruebas de atajos/core.
- 5 pruebas gráficas de QEMU: Vulkan software, Wayland, GTK, XWayland
  autenticado/reinicio/revocación, portapapeles, interacción, gestor de
  ventanas, fondo y rescate. Sin prometer FPS o GPU física.
- Steam wrapper: fixture Linux, autenticación, argumentos, solicitud AF_UNIX
  y rechazo de marcador incorrecto o symlink. No inició Steam real.
- Motor archivos: 7 pruebas Linux; 7 pruebas Python de portapapeles.
- Menú E: arranque QEMU del EROFS 0.50, misma huella ELF y supervisor.
- Comparación de imagen: 168867 entradas fuera del payload con contenido,
  metadatos, xattrs y enlaces intactos; 15 entradas permitidas.
- SUPER GRAFO: reanudación de planes de auditoría, cambios de huellas
  registrados; 101→102 grupos. No acreditar contratos completos por huella.

Estado de METAL pendiente; conservar Hyprland como rescate. No confundir
prueba X11 software con aceleración de Steam/Proton en NVIDIA. Mantener
el objetivo de 75 Hz, la medición de 662.9 MiB del usuario en reposo y evitar
optimizar memoria mediante la eliminación de funciones.

## Instalación (26-12-2026)

A: EROFS y daily 0.50 activados y comprobados por SHA-256. Respaldo completo
0.49 preservado y verificado; EFI, datos y sistema genérico no cambiaron.
Prueba física de Steam y aplicaciones pendiente. Los grupos de origen de la
release se registran como aplicados (no verificados en METAL); la bienvenida
BusyBox queda pendiente EFI, y las referencias/consumidores requieren evidencia
específica. Ver evidencias/grafito-050-qemu-2026-12-26/installation.json y
grupos-release.json.
