# ULTRA Archivos + diagnóstico RAM

25 de diciembre de 2026. Objetivo: navegación cotidiana con arquitectura modular y baja actividad en segundo plano, manteniendo ULTRA Desktop Grafito.

## Elección

WinRust es un proyecto para Windows (Win32/NTFS); su instalador no se usa en ULTRA. COSMIC Files 1:1.11.0-1 del archivo Arch 2026/11/04 se probó solo en QEMU. El ensayo no justificó integrarlo: su proceso abierto midió 188,34 MiB de PSS y la prueba de copia no pasó. Thunar midió aproximadamente 20–21 MiB de PSS. No se instaló COSMIC en la imagen final.

Referencias: [WinRust](https://github.com/irondes/winrust), [COSMIC Files](https://github.com/pop-os/cosmic-files), [paquete oficial Arch](https://archlinux.org/packages/extra/x86_64/cosmic-files/). Los datos medidos son locales al banco, no cifras de esos proyectos.

## Componentes

- Motor propio en Rust, biblioteca estándar, sin crates externos ni unsafe (ELF musl 535.376 bytes). Listado de una carpeta, filtrado local, orden por nombre con carpetas primero, páginas de 200 y metadatos solo para la página visible. Los nombres se transfieren como bytes hexadecimales; no se usan como comandos.
- Interfaz nativa GTK3 (Python/GI como capa visual). No Electron, WGPU ni daemon adicional. Pestañas, historial, barra de ubicación, búsqueda, selección múltiple, vista de detalle, bibliotecas, discos, acciones explícitas.
- El motor ejecuta operaciones mediante argumentos fijos y seguros de GNU cp/mv (sin sobrescritura, sin desreferenciar enlaces en copia) y gio trash. No se promete un motor de copia de bajo nivel nuevo ni borrado permanente. Si existe el destino se detiene; si la papelera no está disponible no borra en su lugar. La lista y el trabajo de archivos se realizan fuera del hilo gráfico.
- Super+E y el dock abren ULTRA Archivos; Super+Alt+E abre Thunar de recuperación. Bibliotecas Steam/GOG, juegos, registros, capturas, discos y USB encaminan rutas al nuevo explorador. SUPER GRAFO permanece independiente.
- Atajos: Ctrl+L ruta, Ctrl+F búsqueda, Ctrl+T/W pestañas, Alt+flechas navegación, F5 refresco, Ctrl+H ocultos, Ctrl+C/X/V copia/corte/pega, F2 renombrar, Ctrl+Shift+N carpeta, Supr papelera con confirmación. Papelera visual y casos especiales se conservan en Thunar. No se reemplazan preferencias MIME particulares del usuario.

## Mediciones QEMU

En la imagen candidata anterior, arrancada sin inyectar los scripts: Thunar 20,94 MiB PSS; ULTRA Archivos 39,67 MiB PSS (71,34 MiB RSS). COSMIC 188,34 MiB PSS en un ensayo anterior del mismo escritorio virtual. No se afirma consumir menos que Thunar. Los tiempos hasta aparición de ventana son aproximados, con latencia del instrumento y renderizado por software.
El motor leyó 5.000 archivos sintéticos, devolvió 200 filas en 4,22 ms de mediana (3 lecturas) y encontró 1 coincidencia exacta. Se verificó copia y renombrado de un archivo con contenido idéntico, rechazo de sobrescritura, movimiento y pruebas Rust (6/6 incluyendo Linux), y Super+E auténtico. Los PID de ULTRA Archivos desaparecieron tras cerrar. No se midieron FPS ni SSD real.

## RAM y residentes

Medición de reposo en el candidato anterior: MemTotal 4.013.664 KiB; MemAvailable 3.580.808 KiB; uso estimado 422,7 MiB. PSS aproximado: Hyprland 181,2 MiB; XWayland 60,3 MiB; Waybar 31,8 MiB; ultra-personalizar 11,0 MiB. La caché de archivos era ~669,6 MiB; no es RAM permanentemente ocupada, no se suma al PSS. No es una medida del hardware físico.

Se elimina el residente de ultra-personalizar cuando el fondo es estático; el fondo automático activa el vigilante con bloqueo de sesión y espera de 30 s. Al salir de modo auto termina por sí mismo. El arranque de prueba confirmó ausencia del proceso (no se eliminan preferencias, modo juego ni servicios de almacenamiento). La suma global cambia entre arranques; no se atribuye toda diferencia al proceso eliminado.

Nuevo comando ultra ram: ejecutable Rust de solo lectura, sin servicio, muestra MemTotal/MemAvailable, memoria usada estimada, caché, slab, swap y PSS por nombre de proceso. Indica cobertura parcial cuando faltan permisos o procesos salen; no lee argumentos ni trata PSS como VRAM. También accesible desde Ajustes > Consumo RAM.

Próxima evaluación: medir el uso físico con RTX, investigar si XWayland puede iniciarse a demanda sin romper la reparación de puntero específicamente en REDlauncher, y analizar auxiliares Python de larga vida (portapapeles/USB/modo juego) antes de cualquier reemplazo. No cerrar servicios a ciegas.

## Imagen unificada, verificación final

- Candidata build/archivos-qemu-20261225-130829/sistema-pc.erofs
  2.919.612.416 bytes, SHA-256 fdd6ff023c471e8860b7c5632c2561582347d04676a22aae7dfa703cce74e0dd.
- Arranque independiente sin inyección: archivos instalados coinciden por SHA-256;
  6 pruebas de motor de archivos Linux, 3 de RAM, 10 Rust terminal/ayuda,
  10 SUPER, 3 centro y 11 controles de categorías. Copia/rename y Super+E
  reales; ambos PID de explorador finalizan. Rust lista 5.000 entradas y 200
  visibles en 4,8 ms de mediana (3 repeticiones).
- QEMU final: PSS ULTRA Archivos abierto 39,79 MiB; Thunar 20,71 MiB;
  RAM global estimada en reposo 451,3 MiB (incluye 20 udev-worker transitorios
  de arranque). Vigilante de fondo estático ausente. ultra ram como UID1000
  imprime memoria y cobertura parcial PSS. Terminal, clipboard, Super+número,
  centro de control y Cage/consola verificados.
- A: conserva la imagen previamente instalada. Falta aprobación específica
  para instalar el candidato unificado con respaldo y EFI intacta, y una prueba
  física de juegos y memoria.

Banco en frío: build/archivos-qemu-20261225-131259.
