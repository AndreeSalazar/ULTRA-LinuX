# ULTRA Desktop: sistema visual y centro de ayuda

## Objetivo

Una interfaz de escritorio coherente, oscura y legible, conservando la identidad
BMO-X con acentos cian y violeta. No se reemplaza Hyprland ni se instala otro
entorno de escritorio completo. Los paneles dejan de animarse continuamente;
se conservan transiciones breves y las opciones de personalización existentes.
Esto no constituye una medición de consumo o de FPS en hardware físico.

## Diseño aplicado

- Panel superior flotante, indicadores compactos y tooltips; dock con iconos,
  acceso a ajustes y ayuda. Fuzzel, Mako y esquinas comparten una geometría suave.
- Centro de ajustes con ocho accesos, invocado desde el dock o Super+I.
- Centro de ayuda en Rust, integrado en TERMINAL.RS: seis categorías, búsqueda
  sin distinguir acentos, navegación con teclado y modo texto accesible.
- Catálogo `src/rootfs/desktop/atajos.tsv` como referencia de los atajos.
  `AYUDA.txt` conserva la alternativa de texto, y la guía anterior queda en
  `docs/GUIA-AVANZADA-ULTRA.md` como referencia histórica.
- Atajos familiares: Ctrl+Alt+T, Super+E, Super+I, Alt+F2,
  Ctrl+Shift+Esc, Alt+Tab, Alt+F4, Alt+Impr Pant, Super+Shift+S.
  Super+F1 y Super+H abren la ayuda del sistema; F1 se reserva a aplicaciones.
  Super+D deja de abrir Discord; Super+Shift+D lo sustituye. No se anuncia
  Super+D como mostrar escritorio hasta tener una acción real.
- La paleta de terminal gestionada respeta la configuración particular de
  Alacritty. Los perfiles existentes mantienen las elecciones del usuario.

## Referencias de diseño (consultadas el 25-12-2026)

- [COSMIC UX](https://system76.com/cosmic/ux): paneles ajustables y tema integrado.
- [COSMIC: uso del escritorio](https://system76.com/support/pop-basics/):
  dock, biblioteca de aplicaciones, ajustes y ventanas.
- [KDE Plasma 6](https://kde.org/es/announcements/megarelease/6/):
  panel flotante y vista general.
- [GNOME HIG: navegación](https://developer.gnome.org/hig/guidelines/navigation.html):
  navegación por vistas y atajos estándar.
- [Windows Fluent](https://learn.microsoft.com/windows/apps/design/design-principles):
  jerarquía visual, tipografía, accesibilidad.
- [Atajos de Windows](https://support.microsoft.com/es-es/accessibility/windows/keyboard-shortcuts-in-windows)
  y [GNOME](https://help.gnome.org/gnome-help/shell-keyboard-shortcuts.html):
  convenciones familiares. No se promete equivalencia completa.

## Validación

El banco `scripts/probar_terminal_qemu.py` opera únicamente sobre archivos
de imagen en build, mediante QEMU/WHPX aislado y renderizado por software.
Comprueba las pruebas Rust, los contratos del menú, las rutas de los atajos,
el portapapeles Wayland, el tema generado, AYUDA, ajustes, Cage y recuperación
a consola. Exporta EROFS tras fsck y calcula SHA-256. Un arranque posterior de
la imagen exportada con `--installed` comprueba los archivos instalados sin
inyectarlos. Aún falta validar en el equipo físico con RTX 3060.

## Próxima etapa propuesta

Unificar indicadores de aplicación activa/abierta, búsqueda de aplicaciones y
configuración, vista de escritorios, notificaciones e iconografía. Priorizar
navegación predecible, contraste, escalado y poca actividad de fondo sobre
efectos decorativos. Medir memoria y CPU antes/después; mantener el modo juego
sobrio y no sacrificar rendimiento por la apariencia.
