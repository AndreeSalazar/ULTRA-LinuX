# GRAFITO: atajos globales del escritorio real (0.50)

Referencia de origen: `src/rootfs/desktop/hyprland.lua` y `atajos.tsv`.
La tabla describe el destino implementado en codigo, no una certificacion de
que cada aplicacion haya abierto en METAL. Las acciones de ventanas siguen
usando el motor nativo Wayland y no requieren Hyprland.

## Ventanas y teclado

| Atajo | Destino en Grafito |
|---|---|
| Super+Q / Alt+F4 | Cierre solicitado al cliente activo |
| Alt+Tab / Alt+Shift+Tab | Ventana siguiente/anterior |
| Super+flechas | Foco direccional |
| Super+1..9 | Escritorio (fila superior) |
| Super+Shift+1..9 | Mover ventana a escritorio |
| Super+Numpad 1..9 | Acomodar ventana por posicion |
| Super+Shift+Numpad 1..9 | Mover ventana a escritorio |
| Super+Ctrl+V | Flotante/mosaico |
| Super+arrastrar izquierdo/derecho | Mover/redimensionar |
| Super+F11 | Pantalla completa existente de Grafito |
| Super+Shift+M | Volver a la consola sin reiniciar |
| Subir/bajar/silenciar (teclas multimedia) | PipeWire, control real; repeticion acotada |
| Ctrl+C/X/V / Ctrl+Shift+C/V terminal | Al cliente, no capturado globalmente |

## Aplicaciones y paneles

| Atajo | Destino solicitado |
|---|---|
| Super+Enter / Ctrl+Alt+T | Terminal |
| Super+E | ULTRA Archivos |
| Super+Alt+E | Gestor clasico |
| Super+Ctrl+E | ULTRA Carpetas (BMO-X) |
| Super+Shift+E | Archivos Windows, ruta montada y protegida por ULTRA |
| Super+F | Busqueda de archivos |
| Super+Shift+F | PERSONAL |
| Super+N | Mousepad en modo acelerado si existe, editor nativo como alternativa |
| Super+B | Brave con perfil persistente |
| Super+G | Brave GPU |
| Super+Shift+D | Discord con su wrapper ULTRA |
| Super+J | Lanzador nativo de juegos; Heronite y Steam separados |
| Super+F10 | Juegos en vivo en TERMINAL.RS |
| Super+F9 | Monitor nativo de Grafito (abre; no usa la tarjeta eww de Hyprland) |
| Super+Esc / Ctrl+Shift+Esc | Administrador de aplicaciones ULTRA real |
| Super+R / Ctrl+Super+R / Alt+F2 / Super+Espacio / Super+Shift+Espacio | Lanzador nativo de aplicaciones |
| Super+Shift+R | Historial de aplicaciones (servicio ULTRA existente) |
| Super+Tab | Lanzador nativo de escritorios |
| Super+H / Super+F1 | Ayuda |
| Super+I / Super+P / Super+M / Super+Ctrl+M / Super+Shift+P | Configuracion nativa; seccion Pantalla/Raton/Apariencia seleccionable |
| Super+A / Super+Ctrl+A | Panel de sonido ULTRA |
| Super+Alt+A | Mezclador Pavucontrol por aplicacion |
| Super+U | Menu dispositivos USB |
| Super+F7 | Almacenamiento |
| Super+F8 | Energia y temperatura |
| Super+V / Super+Shift+V | Historial del portapapeles ULTRA |
| Super+. | Emoji |
| Super+C / Super+Shift+N | Descartar/restaurar notificaciones Mako |
| Super+Shift+G | Informe grafico real (no el menu de efectos de Hyprland) |
| Super+Shift+I | Guardar incidente local |
| Super+Alt+F11 | Iniciar diagnostico de juego; evita conflicto con fullscreen |
| Super+Shift+F11 | Marcar diagnostico de juego |
| Super+Ctrl+F11 | Panel diagnostico de juego |

La apertura se hace con ejecutables y argumentos fijos, dentro de la sesion
Wayland. No se evalua un comando de shell ni se toma DISPLAY de otra sesion.
El lanzador limita solicitudes por ciclo y procesos hijos vivos; los wrappers
conservan sus verificaciones de almacenamiento, perfil y usuario.

## Captura y diferencias pendientes

Impr Pant y Super+S conservan la captura completa nativa, de una sola vez.
No se substituye silenciosamente una captura de region o ventana por una
captura de pantalla: Super+Shift+S, Alt+Impr Pant y Super+Impr Pant requieren
captura selectiva nativa. El menu de capturas original y Super+Shift+A
(efectos animados/sobrios de Hyprland) no se presentan como equivalencia
completa. Los ajustes de pantalla/puntero/apariencia deben usar las
configuraciones de Grafito, no una llamada hyprctl. El selector de energia,
USB y otros wrappers con menus externos requiere validar su UI Wayland real.
El estado de los comandos Steam y juegos GPU depende de XWayland/ABI/DRI3,
no de que se reconozca su atajo.

## Verificacion

- Prueba portable de `shortcut_map.rs`: reconocimiento exacto de modificadores,
  acciones globales, separación de teclas numericas del motor de ventanas,
  no captura de Ctrl+Super+V ni Alt+Tab, exclusividad del codigo IPC Steam.
- Regresiones añadidas a `native_input.rs`: consumo de press/repeat/release,
  no cambiar escritorio con Ctrl+Super+numero, y atajos reales.
- Regresion de tabla fija de comandos en `native_app.rs`.
- Los wrappers y la integracion de entrada en sesion fisica no se consideran
  aprobados solo por estas pruebas; validar dentro del perfil METAL.
