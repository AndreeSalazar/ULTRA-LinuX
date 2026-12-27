# Hyprland Ónix r1 — Esmeralda

Inspiración estética: Noctalia (https://github.com/dottorblaster/noctalia-shell) y el tema verde Catppuccin de dod-250 (https://github.com/dod-250/dod-hyprland-dotfiles). No se incorporaron paquetes, scripts ni recursos ajenos.

- Paleta original: esmeralda #58f5a4, superficies pino oscuro, avisos y lanzador coherentes, foco dorado y relación cian/violeta conservados. Las alertas críticas permanecen rojas.
- Fondo vectorial propio, rasterizado a 1920x1080 una vez por contenido. Sin animación, red, nuevos demonios ni carga continua del fondo.
- Personalización seleccionable; la migración del perfil Hyprland se aplica una sola vez, respalda el estado anterior y no cambia preferencias no visuales. Se puede elegir el perfil Grafito desde Apariencia. No se modifica el compositor GRAFITO ni sus ejecutables.
- Waybar, Mako, Fuzzel, centro ULTRA y cursor de terminal comparten el acento. La interfaz del centro identifica Hyprland en lugar de Grafito.
- Pruebas: 5/5 Ónix, 3/3 centro y 3/3 Esmeralda Linux, incluida rasterización real, preservación de otros perfiles e igualdad de inode/mtime sin reescrituras. VM QEMU 1280x800 por software con dos clientes y centro de configuración real, sin disco físico ni red. Marcador HYPRLAND_ESMERALDA_VM_SCREENSHOTS_PASS.
- Fuentes probadas por montajes temporales sobre la imagen de laboratorio; no se ha instalado ni reconstruido la EFI.