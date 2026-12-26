# Grafito diario 0.46

Eddi Andreé Salazar Matos · 2026-12-26. Perfil diario separado en A:, activado con respaldo exacto 0.44. El ELF es el candidato 0.45 validado; 0.46 agrega integración tipográfica y de iconos en la sesión, no una nueva compilación Rust.

- Noto Color Emoji oficial, OFL 1.1. 10.730.124 bytes en disco; carga según uso, no medición de PSS.
- Fontconfig de sesión integra fuentes del sistema más fuente de emoji. No sustituye archivos de fuentes/configuración de Hyprland ni instala paquetes Arch.
- Super+. selector con 29 secuencias de emoji, 10 símbolos, nombres legibles, búsqueda y copia Unicode íntegra (VS16, ZWJ, modificadores y banderas).
- Lanzador GTK: resuelve iconos de entradas .desktop instaladas cuando existen, luego iconos del tema, y finalmente conserva texto legible sin imagen rota. El dock geométrico Vulkan sigue separado.
- Mantiene las mejoras de diálogos de 0.45, recuperación y restricciones de permisos.

## Fuente y reproducibilidad

[Repositorio oficial Noto Emoji](https://github.com/googlefonts/noto-emoji/tree/e20cbc2bbec1926686be9f9bee7d1d2cfa1fea0e/2D/fonts).
Commit fijo e20cbc2bbec1926686be9f9bee7d1d2cfa1fea0e. Descargado por ruta 2D/fonts/NotoColorEmoji.ttf y 2D/fonts/LICENSE, verificados sus objetos Git e605743d05f261634f0b3f68a439d9b557d8f335 y d952d62c065f3f35fb83a173496e90b21525aef3; SHA-256 en el [manifiesto](../evidencias/grafito-046-qemu-2026-12-26/profile-sha256.json). [Licencia](../evidencias/grafito-046-qemu-2026-12-26/NotoColorEmoji-LICENSE.txt).
Los activos binarios no se incorporan al repositorio; están en build/grafito-046 y en A: con su licencia. scripts/preparar_grafito_046.py prepara, verifica y opcionalmente activa.

## Evidencia QEMU

- Pango/Cairo nativos: cinco casos reales (sonrisa 1569 píxeles cromáticos, corazón 1431, ZWJ 780, bandera 1149, piel 1072). Todos ancho 53, sin glifos desconocidos, texto español y fallback Sans correctos; 8 iconos Adwaita cargados.
- Se reejecutaron 4/4 ensayos GTK Wayland/Vulkan software, incluida regresión de transientes, decoración, portapapeles sintético, tamaño 1080p y dock. 8 flips virtuales a 74.98 FPS activos, p50/p95 13 ms. No equivalen a rendimiento de NVIDIA.
- Primer intento descubrió ausencia de Python Cairo; prueba pasó usando ABI de las bibliotecas nativas sin instalar otra dependencia.
- Tras prueba se actualizó supervisor para aplicar FONTCONFIG_FILE únicamente a la sesión física; ambas sintaxis Bash verificadas. Selector clic/copia y los iconos del lanzador aún requieren prueba física, así como fuentes en Brave y otros clientes.
- Informe: [QEMU](../evidencias/grafito-046-qemu-2026-12-26/report.txt).

## Prueba física

Menú E: Grafito. Alternativa: sh /bmo/ULTRA/GRAFITO/daily-046.sh. Super+. selecciona emoji; Alt+Tab y Ctrl+V. Super+Shift+M vuelve a consola; rescate manual sh /bmo/ULTRA/GRAFITO/daily-044.sh. Hyprland continúa intacto. El instalador comparó hashes EFI, SHA de datos.ext4 y metadata de imágenes EROFS antes/después.
En la siguiente sesión comprobar informe-daily-046-*.txt y GRAFITO_EMOJI_FONT. Aún pendientes popups/subsurfaces completos, XWayland, Steam, Heronite, memoria y latencia METAL.
