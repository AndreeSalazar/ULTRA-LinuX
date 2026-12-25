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

## ULTRA Desktop / Grafito



La segunda etapa incorpora el centro gráfico nativo de escritorio en GTK3, abierto
solo a demanda por un pequeño proceso Python; no se instala un entorno de
escritorio completo ni un navegador para la interfaz. La terminal y la ayuda
interactiva siguen en Rust/Alacritty. GTK3 ya era parte de ULTRA, y los paquetes
de introspección se incorporan desde el archivo oficial de Arch con SHA-256
verificado. El instalador completo incluye python-gobject.

- Aplicaciones: accesos frecuentes y biblioteca de aplicaciones instaladas por
  Gio, con lanzamiento mediante su archivo de escritorio. Entrada libre solo
  filtra resultados; nunca se interpreta como comando.
- Ajustes: tarjetas de apariencia, pantalla, entrada, sonido, almacenamiento,
  energía, USB, tareas, efectos, salud, respaldos y ayuda.
- Escritorios: nueve tarjetas con nombres, estado activo y ventanas reales
  consultadas a Hyprland. No son capturas de ventanas ni se afirma que sean
  miniaturas en tiempo real.
- Ayuda y búsqueda: atajos del catálogo, resultados de configuración y
  aplicaciones. Super+Espacio, Super+I, Super+Tab, Alt+F2, Super+R. Escape
  cierra el centro; Super+Ctrl+R conserva el lanzador rápido anterior.
- Dock: accesos fijos y sección de ventanas abiertas mediante wlr/taskbar,
  con indicador de ventana activa. Fondo negro-grafito estático original
  (generar_grafito.py); no arranca una terminal ni las tarjetas de telemetría
  por defecto. Super+F9 mantiene el acceso a las tarjetas.
- Temas anteriores permanecen disponibles como perfiles. La migración
  grafito-2 respalda los archivos GTK/Fuzzel y personal.json antes de cambiar
  las claves de apariencia; conserva cursor, audio, modo juego y otros ajustes.
- La nueva interfaz no cambia el kernel, políticas de memoria ni drivers.

Queda validar el aspecto en el monitor real y el modo juego en hardware físico.
No inferir ahorro de RAM ni FPS a partir de cambios gráficos solamente.

### Evidencia de la imagen final (25-12-2026)

- Imagen candidata: build/terminal-qemu-20261225-123957/sistema-pc.erofs.
- EROFS: 2,918,907,904 bytes, SHA-256
  1956a77cee2ff2674501a2c4e878f6a6bb09a83c4396c34167e726ddf6abeade.
- Base instalada usada como referencia: SHA-256
  7d026241bf64147c77861f993698b81c2dbf58f25af413421ad3cb4b485f5cbf.
- Exportación con fsck EROFS y verificación del hash. Arranque independiente:
  build/terminal-qemu-20261225-124408. Los archivos instalados coinciden
  por SHA-256, sin sustituir sus scripts en la VM.
- 10 pruebas de terminal y ayuda Rust, 10 del menú SUPER, 3 del centro
  gráfico y 11 controles del menú de categorías; además, verificación de
  tarjetas, migración de perfil con respaldo, portapapeles Wayland,
  ausencia de Foot, recuperación Cage y consola.
- En el arranque final: Super+2, Super+9 y Super+1 seleccionaron realmente
  los escritorios indicados por Hyprland. Super+Shift+2 movió la ventana
  activa al escritorio 2. Búsqueda, Enter, ajustes, aplicaciones, vista general,
  ayuda y cierre mediante Escape comprobados. Centro gráfico 70,61 MiB
  de RSS abierto (QEMU); su PID desapareció tras cerrarlo. No se ejecuta
  como servicio residente.
- Pendiente de instalación física en A: y validación de juegos/RTX 3060.
  No se ha actualizado la EFI ni el kernel con esta imagen.
