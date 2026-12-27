# Hyprland Ónix: foco y ventanas

Se conserva Hyprland 0.57.0 (binario instalado confirmado por informe físico).
No se modifica GRAFITO, el controlador NVIDIA ni el modo juego.

- El borde de foco dorado es una regla de ventana dinámica, de forma que
  personalizar el acento general de la barra no elimina la identificación.
- Los grupos reales de Hyprland tienen borde cian/violeta inactivo, dorado
  activo e indicadores de pestaña. Las ventanas agrupadas se muestran como
  pestañas nativas; no se dibujan falsas ventanas ni se altera su identidad.
- Super+Ctrl+Y marca/desmarca una ventana como relacionada: al perder foco
  lleva un borde cian/violeta, y al recibirlo se vuelve dorada. No cambia el
  mosaico. La marca es voluntaria; no deduce parentesco por título, app-id o
  PID. En 0.57 la API Lua expone grupo real, no la relación XDG parent.
- Super+Alt+Y activa/desactiva grupo nativo. Super+Alt+Izquierda/Derecha
  mueve a un grupo contiguo o lo crea; Super+Alt+Abajo retira la activa.
- Los dos botones globales de la barra y sus atajos accionan el compositor:
  Super+F12 = maximizar/restaurar conservando barra y márgenes;
  Super+Alt+F11 = pantalla completa/restaurar ocupando toda la pantalla.
  Super+F11 continúa siendo el diagnóstico de juego.
- No se inyectan botones en las decoraciones privadas de las aplicaciones.
  Hyprland 0.57 no expone la API de decoración Lua nueva. Esta variante
  evita plugins externos y ofrece controles reales en la barra del sistema.
- Sin trabajo animado continuo, observadores, red ni servicios adicionales.

Referencias oficiales fijadas a versión 0.57:
https://wiki.hypr.land/0.57.0/configuring/core/rules/window-rules/
https://wiki.hypr.land/0.57.0/configuring/core/config-options/
https://wiki.hypr.land/0.57.0/configuring/core/dispatchers/
https://raw.githubusercontent.com/hyprwm/Hyprland/v0.57.0/src/config/lua/objects/LuaWindow.cpp

Pruebas: scripts/probar_onix_hyprland.py, comprobación local de rutas,
reglas y generación personalizada. La validación física de foco/propiedad
y de los clics en la barra requiere una sesión real; no se inició ninguna
ventana de usuario ni se instaló en el disco.

## Ergonomía a demanda (siguiente candidata, no instalada)

- Super+Shift+flechas desplaza la ventana activa por el mosaico; Super+flechas conserva el foco. Super+5 numérico maximiza/restaura con NumLock activado o desactivado.
- Super+Ctrl+N y la campana en Waybar abren los avisos actuales y el historial de Mako, permiten restaurar el último aviso o descartar los visibles; se ejecutan únicamente al solicitarlos. No hay un nuevo proceso residente ni sondeo periódico.
- El historial de aplicaciones recientes conserva sus datos sin reescribir el archivo si el contenido es idéntico. La barra compacta reserva más espacio para otros controles.
- Pruebas en QEMU Linux, 2 vCPU / 2 GiB, sin disco físico ni red: 5 de ergonomía, 10 de ultra-super y 3 del centro; 18/18. Hyprland --verify-config: config ok. Makoctl instalado expone list/history, restore/dismiss. No se verificó una sesión IPC completa ni el comportamiento físico de estos nuevos atajos.
- No se instala esta revisión ni se altera Grafito, la EFI, el kernel o la candidata de TUBO ya instalada. Esperar las mediciones físicas antes de cambiar la política de almacenamiento.
