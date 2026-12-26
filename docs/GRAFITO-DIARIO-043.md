# Grafito diario 0.43

Perfil METAL independiente en A:/ULTRA/GRAFITO. El arranque de rescate, EFI y
EROFS estable 0.39 conservan su contenido; los cuatro artefactos 0.42 se
conservan. El lanzador daily.sh activa 0.43; daily-042.sh permite volver a
la version anterior desde la consola exterior.

## Cambios

- Ante una textura DMA-BUF pendiente de su productor, se conserva el cuadro
  completo mostrado; no se sustituye por un escritorio parcial. Contadores de
  aplazamientos permiten medir el resultado en GPU fisica. No se desactiva
  el sandbox de Brave.
- Maximizar se distingue de pantalla completa; revela las barras al rozar
  el borde, con zona retenida y entrada consumida mientras estan visibles.
- Se conserva el modo preferido; se registra tambien el refresco nativo
  en milihercios. Bloq Num inicial y sincronizacion de LEDs dependen del
  dispositivo fisico. Super+numpad no impide usar el teclado numerico normal.
- Cursor tematico con ruta XCursor local, hotspot y dimensiones fisicas
  nativas, sin escalar con la interfaz. Alternativa vectorial si falta el
  recurso, cursor oculto respetado, cache de malla base independiente.
- Captura de pantalla explicita Print/Super+S: composicion Vulkan a PNG en
  Imagenes/Capturas (o Pictures si corresponde). Negocia TRANSFER_SRC;
  si no esta soportado, informa y no altera el compositor. No hay lectura
  continua GPU a CPU.
- Selector de emojis Super+. y portapapeles Wayland; el usuario mantiene
  abierta la ventana hasta pegar. Noto Color Emoji es fallback CSS, no un
  paquete confirmado; no se promete color emoji ni IME completo.
- Ventanas, atajos y configuraciones incluyen opciones habituales de ULTRA.
  No equivale todavia a todos los protocolos Wayland ni a Hyprland completo.

## Evidencias

Banco aislado Rust: 32 nucleo + 1 audio + 45 KMS/unidades, sin fallos;
2 pruebas reales ignoradas se ejecutaron en QEMU de dos vCPU, 2 GiB,
snapshot, red restringida, pantalla oculta, sin GPU/discos fisicos.

- KMS: 8 flips, 75.02 FPS activos, refresco nativo 74994 mHz (75 Hz
  redondeado), p50/p95 13 ms; recuperacion normal/interrumpida PASS.
- GTK 1920x1080, atlas 8294400 bytes, gestos reales de mover, redimensionar
  y cerrar. Vulkan software 71461 pixeles de cliente real, callback, cache
  SHM y viewport PASS.
- Cursor real ULTRA-Nucleo de 24x24, cache: 1254 vertices, 35112 bytes.
  La primera ronda detecto una asercion antigua de 168 bytes; se corrigio
  para comprobar numero de vertices real x 28 sin reconstruir la malla base.
  Segunda ronda: 2/2 pruebas reales PASS y comando invitado exit 0.
  El verificador Python tambien contenia el literal 168; se actualizo y
  revalido el mismo informe real, sin repetir la VM por ese literal.
- El driver virtio del banco no anuncia IN_FORMATS; DMA fisico y captura
  real de la RTX quedan pendientes de verificacion fisica.
- Informe anterior 0.42 en RTX: 1920x1080@75, 28782 flips, 24679
  presentaciones DMA, FPS activos 72.81, p95 13 ms, 143.2 MiB PSS de
  compositor al final de una sesion con aplicaciones abiertas, no cifra idle.

## Prueba fisica pendiente

Ejecutar desde consola ULTRA:
```sh
sh /bmo/ULTRA/GRAFITO/daily.sh
```
Salir con Super+Shift+M y revisar informe-daily-043-*.txt. Comprobar el
parpadeo de Brave, FPS activos y captura PNG real, Bloq Num y apariencia.
La VM no demuestra esos resultados en RTX.

## SHA-256 de artefactos 0.43

- daily.sh y daily-043.sh: 843fece77f36a03e2497b150b806ccacaaf3b4fb03400a90796bfa163d10e090
- seat-supervisor-043.sh: a4e7f23e83b21863834f66dd10537eea9e630bebb3b39b3425b62e20097a721e
- grafito-kms-043: e58f0c054738a3061185ffb5cecb6c49c351b375abe5cdd9141c1fbcd28c814e
- native-editor-043.py: fd8fe80848c514b178c99166742473eb886f86236c526c07643a2ce409354c8b
- binario de pruebas corregido: 26baa4d1a3d2c6c4a0b870d0383c13fa985da4a1fa972debb65b092e68804472