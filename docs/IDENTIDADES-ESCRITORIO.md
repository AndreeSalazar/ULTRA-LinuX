# Identidades de escritorio ULTRA

- GRAFITO: versión propia de cada binario empaquetado, estable y experimental; no cambia su código ni sus canales congelados.
- Hyprland: versión real del paquete instalado (0.57.0-3 en la imagen de prueba) y revisión independiente de la configuración ULTRA, Ónix r1. Incrementar r1 cuando se publique otra revisión de la configuración, no la versión de Hyprland upstream.
- BusyBox y menú E: dos identidades separadas, doble rombo de GRAFITO en ASCII cian, marca H violeta, sin imágenes, nuevas dependencias ni servicios.
- Teclas intactas: 1 Grafito estable, 2 Hyprland diario NVIDIA, 3 Cage, 4–7 herramientas, 8 Hyprland rescate, 9 Grafito experimental. La selección inicial no cambia.
- Las versiones se leen en cada apertura desde sus metadatos instalados; si falta una versión, se muestra desconocida. No se ejecuta el compositor para obtenerla.
- QEMU aislado: perfil fuente ejecutado por BusyBox, texto con ANSI y sin color, modo recuperación sin menú, entrada E mayúscula, menú Bash en PTY, retorno y fallos de los lanzadores, ausencia de versión Hyprland. Marcadores ULTRA_IDENTIDADES_QEMU_PASS y ULTRA_HYPRLAND_IDENTITY_PTY_PASS. La VM usó Grafito estable 0.50, experimental 0.57 y paquete Hyprland 0.57.0-3.
- Pendiente empaquetar y verificar en metal. El perfil de bienvenida de BusyBox está en la imagen de arranque; requiere reconstruir y validar ese artefacto. No se ha modificado la EFI ni el EROFS instalados.
