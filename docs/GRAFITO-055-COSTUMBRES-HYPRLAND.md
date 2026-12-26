# Adaptacion de costumbres Hyprland a Grafito 0.55

Autor Eddi Andreé Salazar Matos; 26-12-2026. Fuente local: `src/rootfs/desktop/hyprland.lua` y `atajos.tsv`; backend propio `controls.rs`, `shortcut_map.rs`, `native_input.rs`, `native_app.rs`. Similar experiencia, no dependencia de hyprctl ni copia de su codigo. El estado de estas filas significa ruta de codigo, no prueba fisica completa.

| Costumbre Hyprland | Grafito 0.55 | Estado |
|---|---|---|
| Super+Q / Alt+F4 | Cerrar solo ventana enfocada | Existente, conservar |
| Alt+Tab / Alt+Shift+Tab | Ciclo ventana bidireccional | Existente |
| Super+1-9 / Super+Shift+1-9 | Workspace / mover ventana | Existente |
| Super+flechas | Foco direccional | Existente |
| Super+Ctrl+V | Flotante/mosaico | Existente |
| Super+arrastrar izquierdo/derecho | Mover/redimensionar | Existente |
| Super+Enter, Ctrl+Alt+T | Terminal | Existente |
| Super+E/F/B/N | Archivos, buscar, Brave, editor | Existente |
| Super+R/Espacio/Alt+F2 / Super+Tab | Lanzador y vista de espacios | Existente |
| Super+I/M/P, audio y teclas multimedia | Ajustes propios, no utilidades Hyprland | Equivalente general |
| Super+V / Shift+V; Ctrl+V | Historial; clipboard de app no interceptado | Existente |
| Super+F7/F8/F9/F10 | Almacenamiento, energia, monitor, juegos en vivo | Existente; F9 abre monitor, no alterna tarjeta |
| Super+F11 | Diagnostico de juego | Restablecido en 0.55; fullscreen propio Super+Alt+F11, Super+teclado numerico permanece |
| Super+Shift+F11 / Super+Ctrl+F11 | Marcar y panel diagnostico | Existente |
| Print / Super+S | Captura completa propia | Existente; Super+S no reproduce menu Hyprland |
| Alt+Print / Super+Print | Recorta rectangulo visible de ventana enfocada, copia GPU y PNG | Nuevo 0.55; no captura buffer oculto |
| Super+Shift+S | Seleccion modal de region con raton, Escape cancela | Pendiente: no fingir con captura pantalla |
| Super+Shift+A | Alternancia de efectos | Pendiente: no cambiar tema Hyprland desde Grafito |
| Super+Shift+Espacio / Ctrl+R / Shift+P | Categorias, launcher, apariencia | Parcial: abre launcher/ajustes propios |
| Popup, menus contextuales, subsurfaces, selector de archivos | Compositor Wayland debe soportar jerarquia, input y focus | Pendiente P0/P2, no presentar como paridad |
| Raton flat / sensibilidad | Config guardada e input relativo en Grafito | Existente, calibrar A/B, no imponer valor nuevo |
| Dwindle, focus sigue raton | Politica propia de mosaico adaptable | Similar, no identico; conservar experiencia de ventanas y medir foco |

## Gates de adaptacion

No usar herramientas especificas de Hyprland en la sesion Grafito sin adaptador real. No interceptar Ctrl+C/V, teclas extra o releases ajenas. Captura de ventana se limita a geometria visible dentro de la salida, si no hay foco no captura. Region interactiva necesita estado modal y confirmacion de seguro retorno de input. Popups y subsurfaces requieren jerarquia de superficies y clipping antes de abrir menus. Validar cada ruta con cliente real GTK/Wayland y XWayland en QEMU y metal.

Prioridad: primero fluidez y captura visible; luego popups, region y compatibilidad de portales, despues opciones de apariencia y animaciones. No hacer un cambio completo de layout o de drivers solo por imitar otro compositor.
