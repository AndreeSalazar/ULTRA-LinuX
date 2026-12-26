# Grafito diario 0.44

Perfil independiente METAL en A:/ULTRA/GRAFITO. daily.sh activa 0.44; el
lanzador daily-043.sh y los artefactos 0.43 se conservan exactos. EFI,
EROFS permanente, datos.ext4 y perfil de rescate no se modificaron.

## Cambios

- Decoracion Wayland negociada (zxdg_decoration_v1): marco, botones
  minimizar/maximizar/restaurar/cerrar y arrastre por titulo. El contenido
  del cliente se recorta al cuerpo del marco.
- Dock de aplicaciones reales: sigue identidad y foco, selecciona tareas
  de otro espacio, restaura minimizadas y evita iniciar una copia del
  mismo cliente cuando ya existe. Configuracion se abre centrada; selector
  de pantalla e interfaz se refinan.
- Portapapeles Wayland: seleccion primaria y data-control restringido a
  los ayudantes wl-copy/wl-paste instalados. No es una frontera de
  seguridad contra codigo del mismo UID. Para evitar reentrada del
  mutex del registro Wayland, se cachea la identidad SO_PEERCRED del socket
  antes de insertar el cliente; el filtro de visibilidad no consulta el
  backend desde su propio mutex.
- Estado de ventanas, panel, aspecto y telemetria actualizados. Se conserva
  la politica anterior de no presentar escenas incompletas cuando un
  DMA-BUF no esta preparado, sin desactivar sandbox ni leer frames
  continuamente. Las cifras METAL nuevas deben medirse.

## Evidencias

Rust aislado: 36 nucleo + 1 audio + 47 KMS/unidades sin fallos. Banco
QEMU: 2 vCPU, 2 GiB, snapshot, red y pantalla limitadas, sin discos ni GPU
fisicos. Puerta estricta PASS:

- KMS: 8 flips, 74.98 FPS activos, 74994 mHz, p50/p95 13ms,
  recuperacion normal/interrumpida, D-Bus y seatd PASS.
- 3/3 pruebas reales: vista GTK 1080p, mover/redimensionar/cerrar,
  decoracion negociada con acciones reales, portapapeles sintético
  exacto 21 bytes, Configuracion 1030x760 en (445,127) y activacion
  sin duplicado, dock con cambio de espacio y restauracion de minimizada.
- Vulkan software: 71461 pixeles cliente reales, callbacks, viewport,
  cache SHM, cache cursor 1254 vertices y 35112 bytes.
- Primer banco detecto bloqueo de registro Wayland al consultar
  credenciales desde el filtro de anuncios globales; se arreglo sin
  ampliar autorizaciones. Segundo banco detecto dos fallos de fixture:
  dock iniciaba en el mismo espacio al que intentaba cambiar; cliente
  de decoracion saltaba IDs Wayland. Se corrigieron ambos, despues el
  banco completo ejecuto 3/3 con 0 fallos y las comprobaciones Python
  estrictas fueron aprobadas. No se relajaron las pruebas para instalar.

Fisico 0.43 confirmado (no es medicion de 0.44): 1920x1080@75
(74973 mHz nativos), 24772 intervalos activos, 67.59 FPS activos,
p50=13ms/p95=26ms, 1024 aplazamientos DMA conservando frente anterior.
Captura PNG 1920x1080 guardada, 8294400 bytes leidos una vez,
continuous_readback=0. Cursores ULTRA-Nucleo 28x28, formas texto, flecha,
puntero, mover y resize presentes. PSS compositor 159503 KiB, sistema
1914 MiB al final de sesion activa, CPU3%; restauracion METAL PASS.
No equivale a medicion idle ni benchmark de juegos.

## Prueba fisica siguiente

Desde consola ULTRA ejecutar:

```sh
sh /bmo/ULTRA/GRAFITO/daily.sh
```

Salir con Super+Shift+M y revisar informe-daily-044-*.txt. Verificar
fisicamente interacciones de Brave y otras aplicaciones, arrastrar,
ventanas, portapapeles, configuracion, dock y tiempos RTX, y captura
real mediante Print/Super+S. No se promete paridad total con Hyprland:
protocolos, compatibilidad y ahorro de recursos requieren pruebas reales.

## SHA-256

- daily.sh y daily-044.sh: 1f52dca07a9c4b928d34a114c39aee7618ce74dbc45f56fdbd9313bd46d75f52
- seat-supervisor-044.sh: 363ae27fa31421c8c996204724f18130ea5d8ce612100631deca806e75ec5295
- grafito-kms-044: 2c3afa51a3b402452b6e20bbaea4c9a698880a3e374600695492c9590a31e72b
- native-editor-044.py: e68019a0121c69e4f7690ea9a8bb054d3c245ff103bff273d09ceffa70036b53
- pruebas nativas finales: 229067489b3473716e3d3d5b116677efb8f14b57ee116ac9d97b82f7a5b0224b