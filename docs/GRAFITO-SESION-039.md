# Grafito 0.39 — sesión de menú ULTRA
- El menú e conserva la opción 6 (consola), 2 (Hyprland NVIDIA), 3 (Cage software), 8 (Hyprland automático). La primera opción inicia Grafito Vulkan/Wayland experimental.
- Sesión persistente sin límite de 60 segundos; Super+Shift+M restaura KMS y regresa al menú. Escape llega a la aplicación. Los modos LAB de prueba conservan su límite.
- Inicio en espacio 01 con editor GTK Wayland real. Icono Aplicaciones vuelve a abrir el editor; Biblioteca abre ULTRA Archivos (sin prometer soporte de popups o render acelerado). Procesos propios gestionados con límite.
- Los dos buffers Vulkan conservan la malla de cada escritorio. Movimiento ordinario del cursor sube solo seis vértices (168 bytes) en vez de regenerar la escena de varios MiB; los hover/cambios reales invalidan la malla. Espera por descriptores de Wayland e input en reposo (máximo 40 ms antes de revisar seatd).
- 33 pruebas normales y 2 reales en VM, GTK y wl_shm+Vulkan software, más ocho flips KMS sin temporizador y restauración por señal. Aún pendiente linux-dmabuf de clientes acelerados; no es sustituto para juegos/Brave hasta validar esto.
- Ruta de recuperación directa: sh /bmo/ULTRA/GRAFITO/session.sh (solo BusyBox). La entrada del menú se empaqueta por separado contra copia exacta de la imagen PC.
