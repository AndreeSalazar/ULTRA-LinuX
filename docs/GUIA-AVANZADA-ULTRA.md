# Guía avanzada (referencia de la versión anterior)

Los accesos actuales están en el Centro de ayuda; esta referencia conserva explicaciones operativas.

ULTRA LinuX - escritorio con ventanas
====================================
SUPER es la tecla Windows.

ultra estado              Kernel, Brave, espacio y vm.max_map_count
ultra buscar              Consultar Brave y el canal de ULTRA
ultra actualizar          Actualizar Brave y preparar ULTRA si hay clave
ultra espacio             Ver discos y respaldos
ultra juegos              Revisar los juegos y el lanzador
ultra bibliotecas         Detectar bibliotecas de Steam
ultra actualizar brave    Instalar Brave estable para tu usuario. Reinicia Brave.
ultra actualizar sistema  Descargar y verificar ULTRA con clave oficial. No instala.

SUPER + Enter       Nueva terminal Rust (Alacritty)
Ctrl + Shift + C/V   Copiar/Pegar en la terminal; Ctrl+C conserva SIGINT
SUPER + R           Buscar aplicaciones (flechas y Enter)
SUPER + E           Archivos (Thunar)
SUPER + F           Buscar archivos por nombre o texto, leer y localizar en Thunar
SUPER + Shift + F   Biblioteca PERSONAL (Documentos, Descargas, Imágenes, Música y Vídeos)
SUPER + F7          Almacenamiento por volumen, revisar registros, papelera y respaldos
Ctrl + Alt + T      Nueva terminal
Alt + F4            Cerrar la ventana activa
Alt + Tab           Cambiar de ventana (Mayús invierte el orden)
SUPER + Shift + R   Aplicaciones recientes abiertas desde el lanzador
SUPER + Ctrl + E    Carpetas BMO-X: iconos donde quieras (G rejilla, L candado, Ctrl+Z)
SUPER + N           Editor de texto (Mousepad)
SUPER + B           Brave y pagina local de pruebas
SUPER + G           Diagnostico GPU de Brave
SUPER + Shift + G   Graficos: informe Vulkan/OpenGL, cubo y validacion
SUPER + P           Pantallas: resolucion, Hz y escala por monitor
SUPER + Shift + E   Abrir Windows NVMe en solo lectura (/windows)
SUPER + H           Esta ayuda
SUPER + Space       Centro SUPER: accesos rapidos con iconos
SUPER + Shift+Space Categorias completas
SUPER + F1          Atajos habituales del escritorio y acceso a los de ULTRA
SUPER + S           Menu de capturas y ultimo resultado
SUPER + Shift + A   Alternar efectos vivos / reducidos
SUPER + Shift + P   Personalizar: colores, fondo, ventanas, barra, dock, avisos y letra
SUPER + Shift + I   Guardar incidente: eventos del kernel, memoria y registros del momento
ultra-incidente medir  Mide 30 s de CPU, memoria y disco. Ejecuta antes de verificar o descargar.
Impr Pant           Captura de la pantalla activa (se copia y se guarda en ~/Imágenes/Capturas)
SUPER + Shift + S   Captura de una region; Esc cancela
SUPER + Impr Pant   Captura de la ventana activa
SUPER + C           Limpiar notificaciones
SUPER + Shift + N   Recuperar el ultimo aviso cerrado (repetir para mas)
SUPER + V           Portapapeles persistente: texto, imagenes y pines
SUPER + Tab         Elegir escritorio 1..9; guia de organizacion
SUPER + Shift + V   Portapapeles (atajo anterior compatible)
SUPER + A           ULTRA Sonido: volumen, ecualizador y perfil Fuerte
SUPER + Ctrl + A    Abre el mismo panel de sonido
SUPER + Alt + A     Menu de audio maestro y salidas por aplicacion
SUPER + F10         Juegos detectados y consumo CPU/RAM/GPU en vivo
SUPER + F9          Tarjetas de equipo en vivo (eww): mostrar u ocultar
SUPER + Esc         Administrador: cerrar procesos y limitar CPU/RAM de su arbol
SUPER + F11         Captura de recursos Warframe (2 min)
SUPER + Ctrl + F11  Panel de diagnostico Warframe
SUPER + Shift + F11 Marcar el momento del tiron en la captura
Shift derecho+F12   Mostrar/ocultar MangoHud dentro de juegos compatibles
Shift izquierdo+F2  Grabar FPS/frametime a CSV local (hasta 10 min)
SUPER + J           Juegos: Heronite (Steam/GOG), bibliotecas y espacio disponible
Teclas multimedia   Volumen maestro +/- y silencio
SUPER + Q           Cerrar la ventana activa
SUPER + Ctrl + V    Alternar ventana flotante
SUPER + flechas     Cambiar el foco
SUPER + 1..9        Cambiar de escritorio
SUPER + Shift + 1..9  Mover ventana a otro escritorio
SUPER + arrastrar con boton izquierdo/derecho: mover/redimensionar
SUPER + Shift + M   Terminar Hyprland y volver al menu/consola

La barra muestra CPU, RAM y enlace de red; enlace no garantiza Internet.
Clic en CPU o RAM: los 15 procesos que mas consumen; eliges uno y lo cierras,
lo fuerzas, o lo limitas a 50% de un nucleo o 2 GiB (cerrar pide confirmar).
Clic derecho en CPU o RAM: administrador completo ordenado por eso (O cambia).
Los procesos del escritorio (Hyprland, waybar, audio...) no aparecen ni se cierran.
El dock inferior abre Brave, archivos, terminal y editor con el raton.
El boton BMO-X abre el centro con teclado; Escape lo cierra.
En NVIDIA se activan animaciones breves, sombras y desenfoque ligero.
El modo software inicia con efectos reducidos. Se pueden cambiar en el centro.
Pantallas ofrece modos anunciados por el monitor y pide confirmar cada cambio.
Si no confirmas, intenta volver al ajuste anterior en 20 segundos.
Los ajustes confirmados se guardan en el home; al iniciar se prueban de nuevo
con confirmacion. Sin home persistente se pierden al apagar.
Modo juego: con un juego en pantalla completa (Steam/Proton, .exe o gamescope)
se apagan animaciones, desenfoque, sombras y el borde que gira, y los avisos
quedan en silencio salvo los criticos. Al salir del juego todo vuelve.
Sonidos, modo juego, fondo vivo y fondo segun la hora se eligen en SUPER + Shift + P.
Cada elemento tiene su sonido: ventanas, escritorios, menus, avisos, volumen,
capturas y procesos. Sonidos: basicos deja solo los avisos importantes.
Fondo vivo: lluvia, aro que gira y letreros que fallan; quieto durante juegos.
Fondo ciudad-3d (o perfil Ciudad 3D): vuelo en 3D por una avenida neon; la primera
vez tarda unos 20 s en prepararse y mientras se ve el fondo Neon.
Fondo imagen-viva: anima tu propia imagen de ~/Imágenes (lluvia, barrido, glitch).
Tarjetas (SUPER + F9): CPU, RAM, GPU, red, discos y temperatura; clic en CPU o RAM
para ver y cerrar lo que mas consume.
Pulsa Q para cerrar esta ayuda. Cerrar una terminal no cierra el escritorio.

Si D: y ULTRA-juegos.ext4 estan disponibles, el home es persistente en ext4.
Steam, Heronite, Proton, configuracion y partidas se guardan alli.
El juego de D: se lee como base; las escrituras van a una capa ext4 separada.
Sin ese almacenamiento la sesion usa un home temporal en RAM. No guardes aqui archivos
que necesites conservar tras apagar. No se han migrado datos personales.
La recuperacion software del menu sigue disponible si falla Hyprland.
Brave usa Wayland y su sandbox. Su perfil sigue el home activo de esta sesion.
El llavero puede pedir crear una clave o desbloquearse al primer uso de Brave.
Usa una clave no vacia. No es la contrasena de Gmail; ULTRA no la automatiza.
La red por cable intenta DHCP; Wi-Fi aun requiere validacion.
USB tiene prioridad de audio; pavucontrol permite cambiar salida y volumen por app.

Rust: la primera vez, en una terminal, "rustup default stable" (descarga unos
300 MB al home). Con almacenamiento persistente queda guardado; con home en
RAM se pierde al apagar. Los proyectos con rust-toolchain.toml, como BMO-X,
eligen su propia version solos.
SUPER + M            Mouse y teclado: velocidad, rueda y distribucion
SUPER + Ctrl + M     Tambien abre Mouse y teclado
Discord oficial: Super+D. Su instalacion y sesion se conservan en el home persistente.
Sonido: Super+A abre ULTRA Sonido: volumen, graves, ecualizador de 5 bandas,
  amplitud 3D y Auriculares 3D, con perfiles (Musica, Juegos, Cine, Voz...).
  Funciona en cualquier salida y evita la saturacion. Super+Alt+A: menu clasico.
USB: Super+U abre, respalda o expulsa pendrives y discos USB (vfat, exFAT, NTFS, ext4).
  Se montan solos en /run/media/ultra; expulsa siempre antes de retirarlos.
Disco Personal: D: es exFAT "PERSONAL", compartido con Windows. ULTRA lo
  monta en /personal (acceso ~/Personal). /juegos es el volumen ext4 del home persistente.
  En Thunar: Ctrl+L escribe una ruta, Ctrl+C copia, Ctrl+X corta, Ctrl+V pega,
  F2 renombra y Supr envía a la papelera cuando el volumen lo admite.
  Abre imágenes con Ristretto y audio con Pragha desde Thunar o el centro SUPER.
Respaldo: cada dia se guarda configuracion, llavero y partidas en /personal/ultra/respaldos
  (otro SSD, ultimos 10) o, sin disco Personal, en ~/.local/share/ultra/respaldos
  (ultimos 5). 'ultra-respaldo restaurar ARCHIVO'
  extrae en ~/Restaurado sin sobrescribir nada.
Heronite usa la AppImage oficial actualizable en ~/.local/share/ultra/apps/heronite.
Boton de encendido (arriba): Apagar, Reiniciar, Suspender o Volver a consola.
Juegos: Estado del lanzador muestra la etapa del ultimo inicio; Steam / cliente directo abre el cliente nativo.
