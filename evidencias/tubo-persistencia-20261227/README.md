# ULTRA TUBO + Ónix + persistencia única

27 dic 2026, candidata revisada de la imagen ba0d1b3.
- Imagen: build/ultra-tubo-persistencia-20261227-121652/sistema-pc.erofs.
- Tamaño 2.960.867.328 bytes. SHA-256:
  3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d.
- Base exacta Grafito 0.57 (289bf54e267721e5e7c902b7ec4f87430869fb4516b5cd0fe4c2764c3ad97df9).
- 13 rutas permitidas (12 sustituciones y 1 nuevo módulo):
  manifiesto imagen.json. Comparación integral: 168.903 entradas intactas,
  5.509.590.472 bytes regulares verificados. fsck/montaje EROFS correcto.
- Pruebas independientes: 54 pruebas de persistencia Linux UID1000
  (build/persistencia-qemu-20261227-121449/serial.log).
  20/20 perfiles SATA, 10/10 latencia, 4/4 configuración de tema,
  5/5 tests Ónix, y los 4 consumidores nuevos importan el módulo
  instalado en libexec. Hyprland confirmó config ok.
- Arranque QEMU de la candidata: canal 0.50 / 0.57 conservados,
  13 SHA verificados. TUBO rechaza disco virtual en lugar de tocarlo.
  Waybar y Hyprland arrancan; la restauración de entrada responde
  con éxito y el módulo común no ejecutable existe.
- Clics sobre glifos dorados detectados en framebuffer de 1280×800:
  maximizar (fullscreen=1), clic restaurar (0), pantalla completa (2)
  y atajo restaurar (0), comprobados por hyprctl clients para la misma
  ventana Mousepad. Capturas sin pérdida. No se automatiza parentesco
  XDG: la relación neón es explícita mediante marca/grupo.
- Los informes de terminal copiados están normalizados, los originales
  se conservan bajo build. No se mide rendimiento físico con QEMU.
- A: permanece intacta; Grafito y kernel no modificados. La candidata
  anterior permanece hasta que el usuario decida instalar. Tras la
  autorización, verificar SHA/estado de A:, respaldo y comprobar imagen.
  Comparar carga real misma partida desde Hyprland con descargas pausadas,
  luego escritura y TUBO si la contención se reproduce; no promover por
  pruebas sintéticas ni por el número de eventos acumulados.
