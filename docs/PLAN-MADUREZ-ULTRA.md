# Plan para madurar ULTRA como Linux personal

Este plan describe lo necesario para que el dueño pueda mantener ULTRA por su
cuenta: conservar sus archivos, instalar aplicaciones, actualizar el sistema,
recuperarlo si una actualización falla y entender los errores. No intenta
convertir la sesión de escritorio en administrador permanente.

## Estado comprobado en el PC

- El informe más reciente identifica `/juegos` como ext4 `clean with errors`,
  con 13 errores registrados. Tiene unos 122 GiB libres. Cyberpunk escribe en
  esa partición. El monitor de salud pide apagar ULTRA para repararla.
- El volumen Personal tiene unos 102,5 GiB libres y es exFAT. Sirve para
  intercambiar o guardar copias, pero los datos de juegos y el home Linux están
  en `/juegos`.
- La red Ethernet negoció a 100 Mb/s aunque la tarjeta admite 1000 Mb/s. La
  velocidad máxima teórica en esa conexión es 12,5 MB/s, antes de gastos de
  protocolo.
- El kernel del informe es `7.3.0-rc7-pc`, un candidato previo a la versión
  estable. Kernel.org reserva `-rc` para pruebas de desarrollo; para uso diario
  conviene una versión estable mantenida, con otra versión recuperable.
- La base Arch se empaqueta en EROFS de solo lectura. `/arch` recibe una capa
  temporal en RAM: instalar allí con pacman no crea una instalación permanente
  y puede consumir memoria. El usuario `ultra` se crea con la contraseña
  bloqueada en `scripts/build-baseline.sh`.
- Hay un constructor de imágenes y herramientas Windows que verifican hashes y
  guardan una copia de la imagen anterior durante la copia. Esa copia protege
  ante ciertos errores de transferencia, pero no revierte automáticamente un
  sistema que se instaló y luego no arranca. El diseño A/B todavía figura como
  trabajo futuro en `docs/ARRANQUE-SIN-GRUB.md`.
- No encontré en los componentes revisados un actualizador del sistema desde el
  escritorio. La reparación ext4 tampoco debe hacerse desde la sesión montada.
- Se añadió `scripts/ultra-release.py` para preparar manifiestos Ed25519 y
  descargar/verificar los assets de un GitHub Release. La compilación registra
  commit, limpieza de fuentes y el paquete de fuentes. Aún faltan la clave
  pública oficial dentro de ULTRA, un Release publicado y el instalador A/B; el
  comando de escritorio `ultra-actualizar` solo deja los archivos verificados
  en el home persistente y se detiene si `/juegos` no está sano.
- El código ahora refresca desde el supervisor una vista reducida y de solo
  lectura del estado de los discos. El actualizador de usuario la acepta solo
  si se generó en los últimos 180 segundos; no invoca comprobaciones de bloque
  que requieren root.
- El código fuente ahora consulta el estado ext4 antes de montar `/juegos` para
  escritura y rechaza el montaje cuando registra errores; si aparecen errores
  nuevos mientras está montado, pide remontar en solo lectura y el lanzador de
  juegos se detiene si detecta ese modo. Esta barrera todavía no está en la
  imagen instalada y no reemplaza la reparación offline.

## Meta más ambiciosa: base propia, sin depender de Arch

Hoy ULTRA es una distribución propia en integración y comportamiento, con
kernel/configuración, init, arranque, capas, herramientas y escritorio propios;
su espacio de usuario todavía se construye con paquetes binarios de Arch y
`pacman`. La meta de independencia es retirar Arch del sistema que arranca y
del proceso de publicación. El taller Arch puede seguir siendo una herramienta
temporal mientras se construye un taller propio.

“Desde cero” no exige volver a escribir Linux, glibc, Wayland, drivers o Wine.
Significa escoger componentes upstream, fijar sus fuentes y versiones,
construirlos en un entorno controlado, integrarlos con recetas ULTRA y mantener
sus dependencias y actualizaciones. Linux From Scratch enseña a construir una
base, pero deja abierta la decisión del gestor de paquetes; BLFS añade piezas
como redes, escritorio, sonido y aplicaciones. Eso implica que ULTRA debe
definir y mantener su propio ciclo de paquetes y seguridad. [LFS](https://www.linuxfromscratch.org/lfs/view/stable/),
[gestión de paquetes en LFS](https://www.linuxfromscratch.org/lfs/view/development/chapter08/pkgmgt.html),
[BLFS](https://www.linuxfromscratch.org/blfs/).

### Etapas de independencia

1. **Inventario y repetibilidad.** Separar dependencias del taller de las del
   sistema instalado. Para cada componente del sistema, registrar origen,
   versión, licencia, hash/firma, opciones de compilación, dependencias,
   parche ULTRA y pruebas. La misma receta debe producir una imagen identificada
   por su manifiesto.
2. **Arranque propio mínimo.** Construir toolchain cruzado, libc, shell,
   coreutils, util-linux, kmod, herramientas de almacenamiento/red y las
   bibliotecas que necesita el init actual. Empaquetar una raíz EROFS mínima y
   arrancarla en QEMU sin `/usr` de Arch ni `pacman`.
3. **Escritorio completo.** Añadir por capas DBus, Wayland/compositor, entrada,
   PipeWire, portales, navegador, Vulkan y multimedia. Para el objetivo actual
   de juegos hay que resolver además multilib, NVIDIA/Vulkan de 32 y 64 bits,
   Wine/Proton, Heroic y runtimes de juegos; LFS base por sí solo no trae ese
   ecosistema.
4. **Paquetes y aplicaciones.** Mantener la base como imagen completa e
   inmutable, con A/B. Para aplicaciones de usuario, empezar con Flatpak por
   usuario o un formato portable revisado. Si ULTRA administra paquetes nativos,
   definir recetas, dependencias, versiones ABI, firmas, conflictos,
   desinstalación, configuración, actualizaciones y reversión antes de
   desplegar un catálogo. LFS no elige ese gestor por nosotros.
5. **Constructor independiente.** Construir las imágenes desde un taller
   aislado con fuentes verificadas y cachés. Después, intentar reconstruir la
   siguiente generación desde una versión ya arrancable de ULTRA. Mantener una
   máquina virtual de taller como recuperación para no bloquear el sistema
   personal si una receta falla.
6. **Salida gradual de Arch.** Retirar del rootfs sus paquetes uno por uno,
   generar comparación de ABI y contenido, y promover la nueva base solo cuando
   haya arrancado y pasado la matriz funcional. Arch deja de ser dependencia del
   producto al no quedar paquetes, scripts de repositorio ni actualizaciones
   Arch en la imagen publicada.

No conviene empezar escribiendo un gestor de paquetes completo. La base
inmutable con actualizaciones A/B y un manifiesto firmado resuelve las
actualizaciones de sistema. El catálogo de aplicaciones de usuario puede
desarrollarse como una pieza separada. Esto reduce el trabajo privilegiado y
evita que una instalación o dependencia rota destruya la base.

### Rendimiento: exprimir con mediciones

Un sistema construido desde fuentes no es automáticamente más rápido. Cada
cambio debe comparar la misma máquina, versión, energía, temperatura y tarea.
Registrar al menos:

- tiempo desde encendido hasta escritorio utilizable;
- RAM libre y memoria de la sesión en reposo y bajo carga;
- tiempo de apertura de Heroic y carga de un juego;
- FPS promedio y percentiles bajos/tiempos de cuadro en Cyberpunk;
- velocidad de descarga y de escritura/descompresión en `/juegos`;
- consumo, temperaturas, errores y tiempo de recuperación tras una actualización.

Optimizar primero el cuello medido: ahora hay que reparar `/juegos` y corregir
Ethernet a 1 Gb/s antes de valorar I/O o descargas. Después medir kernel,
configuración de CPU, cgroups, zram, compresión EROFS, compilación y cachés por
separado. `perf` y las herramientas PSI del kernel ayudan a encontrar el coste
real; [guía de perfilado del kernel](https://docs.kernel.org/admin-guide/workload-tracing.html),
[zram](https://docs.kernel.org/admin-guide/blockdev/zram.html).

Evitar activar `-O3`, `-march=native`, zram, ajustes de scheduler y cambios de
swappiness como un paquete de “máxima velocidad”. Pueden perjudicar estabilidad,
compatibilidad o latencia. Mantener una imagen genérica de rescate y aceptar una
optimización solo si mejora una métrica acordada sin romper los juegos,
actualizaciones ni recuperación.

## Prioridad 0: proteger `/juegos`

1. Apagar ULTRA normalmente. No instalar ni actualizar nada en `/juegos` hasta
   revisar el sistema de archivos.
2. Copiar primero los archivos personales y partidas recientes a otro disco.
   El respaldo del informe tiene alrededor de 21 horas; comprobar que incluye
   los cambios posteriores.
3. Arrancar desde un USB Live/Rescue. Identificar la partición por UUID y
   confirmar que no esté montada. Revisar el estado físico SMART y los errores
   de E/S antes de reparar. Si la unidad reporta fallos físicos, priorizar una
   copia/imagen y recuperación de datos.
4. Solo con respaldo y la partición desmontada, revisar ext4 y aplicar las
   reparaciones recomendadas. Reiniciar ULTRA y comprobar que `/juegos` monta
   limpio, que los archivos importantes abren y que el informe de salud queda
   verde. La guía de [e2fsck(8)](https://man.archlinux.org/man/e2fsck.8.en)
   advierte que en general no es seguro ejecutarlo sobre un sistema montado.

## Prioridad 1: separar uso diario y experimentación

- Mantener un canal **estable** para el PC y uno de desarrollo. El PC debe usar
  un kernel estable mantenido; los `-rc`, sanitizadores y cambios de laboratorio
  se prueban aparte. El kernel y sus módulos, NVIDIA y la imagen EROFS deben
  llevar versiones compatibles entre sí.
- Conservar una opción de arranque anterior que funcione. Si ULTRA mantiene un
  kernel personalizado, preparar y validar también una configuración de
  recuperación que reconozca el hardware real.
- Publicar una versión con número, fecha, commit fuente, kernel, lista y versión
  de paquetes, perfiles de hardware y notas de cambios. Validar la procedencia y
  la firma de las fuentes; el SHA-256 detecta cambios, pero no identifica por
  sí solo quién publicó una imagen.

Kernel.org explica la diferencia entre versiones `-rc`, estables y de soporte
extendido en su [página de versiones](https://www.kernel.org/releases.html).

## Prioridad 2: actualizaciones que se recuperan solas

La opción más coherente con EROFS es mantener la base inmutable y actualizarla
como imagen completa, en lugar de dejar que pacman mezcle paquetes en una capa
temporal.

1. El actualizador revisa salud del almacenamiento, espacio libre, alimentación
   y red antes de empezar. Si `/juegos` tiene errores o está ausente, detiene la
   instalación y explica cómo recuperar.
2. Descarga en segundo plano una versión publicada y muestra tamaño, cambios,
   kernel, espacio necesario y reinicio requerido. Verifica la firma digital y
   el hash antes de escribir.
3. Escribe la nueva imagen en una ranura inactiva **A/B**, conserva la anterior
   y no toca `/datos`, `/juegos`, perfiles ni partidas.
4. Arranca la imagen nueva en modo de prueba. Un servicio de salud comprueba
   montaje, red, sesión, gráficos y almacenamiento; solo entonces la declara
   buena. Si falla el arranque o vence el plazo, el firmware vuelve a la imagen
   anterior.
5. Mantiene un registro legible para el dueño: qué se actualizó, cuánto tardó,
   dónde falló y cómo volver atrás. No reinicia sin avisar mientras se usan
   juegos o hay archivos abiertos.

El instalador actual ya comprueba espacio y hashes y guarda una imagen anterior
durante ciertas copias. La firma Ed25519, la descarga de GitHub y la validación
de manifiesto ya están implementadas en una herramienta de publicación/staging;
el comando del sistema también protege el almacenamiento y prepara el staging.
La clave oficial, el canal publicado, A/B, la comprobación posterior al arranque
y la reversión automática siguen pendientes. Arch solo admite
actualizaciones completas: el actualizador no debe hacer `pacman -Sy` y dejar
los paquetes a medias; debe sincronizar y actualizar todo el conjunto, como
explica la [guía de mantenimiento de Arch](https://wiki.archlinux.org/title/System_maintenance).

## Prioridad 3: permisos y programas sin depender de sudo

No tener `sudo` no impide tener un escritorio personal completo. La sesión
normal debe seguir siendo de usuario. Hay dos rutas válidas para tareas de
administración:

- **Recomendada para ULTRA:** un servicio pequeño de sistema expone acciones
  concretas —por ejemplo, instalar una imagen verificada, reparar un montaje o
  cambiar una opción— y pide autenticación para esa acción. El agente gráfico
  muestra qué se va a cambiar. No acepta shell, rutas o comandos arbitrarios.
  Esto encaja con [polkit](https://www.freedesktop.org/software/polkit/docs/latest/polkit.8.html),
  siempre que se instalen y arranquen el servicio, las políticas y el agente de
  autenticación.
- **Ruta sencilla de compatibilidad:** crear una cuenta administradora con
  contraseña, instalar sudo y permitir únicamente a ese usuario administrar
  con contraseña. No usar `NOPASSWD: ALL`. La cuenta `ultra` actual está
  bloqueada, por lo que esa decisión requiere definir cómo se autentica el
  propietario o crear una cuenta administradora recuperable.

La autorización de administración por sí sola no hace persistentes los
paquetes: hoy la capa de `/arch` vive en RAM. Para aplicaciones cotidianas se
puede ofrecer Flatpak por usuario en el home persistente; para componentes de
ULTRA y paquetes nativos de Arch, integrarlos en la siguiente imagen completa.
Flatpak documenta instalaciones de sistema y por usuario en
[Using Flatpak](https://docs.flatpak.org/en/latest/using-flatpak.html). Evitar
actualizaciones nativas parciales: Arch requiere actualizar el conjunto entero.

## Prioridad 4: almacenamiento, copias y recuperación

- Separar sistema, configuración, home, bibliotecas y cachés; no guardar nada
  importante en tmpfs ni en la capa temporal.
- Verificar por UUID que `/juegos` está montado antes de permitir que Heroic,
  GOG, Steam o el actualizador escriban. Un fallo de montaje debe dar error
  claro y detener la operación, nunca crear por accidente otro home vacío en
  RAM.
- Hacer copias automáticas, versionadas y con comprobación de integridad; dar
  opción de guardar partidas/configuración por separado de los juegos grandes.
  Probar una restauración completa, no solo la creación del archivo de respaldo.
- Mostrar SMART, errores ext4, espacio, inodos y desgaste cuando el dispositivo
  lo soporte. Al detectar errores, bloquear nuevas escrituras de instalación y
  ofrecer una guía de rescate.
- Preparar un USB Live de rescate que incluya herramientas ext4, diagnóstico
  SMART, red y una guía sencilla. Mantener copias de la imagen estable y sus
  hashes fuera del disco que se actualiza.
- Conservar registros del último arranque y del bloqueo. Evaluar pstore/ramoops
  cuando firmware y kernel lo soporten.

## Prioridad 5: red y tiempos de instalación

1. Corregir la negociación Ethernet a 1 Gb/s: revisar puerto del router/switch,
   cable y autonegociación; medir después la velocidad real.
2. Registrar el mirror utilizado y medir descarga antes de cambiar ajustes.
   Configurar descargas paralelas de pacman solo para la etapa de construcción,
   y mantener la lista de mirrors actualizada.
3. Mostrar progreso real en Heroic y en el actualizador: descarga, verificación,
   extracción, escritura y tiempo restante son etapas distintas. Registrar el
   error exacto de Heroic sin exportar contraseñas ni tokens.
4. Medir memoria y E/S durante una instalación larga. Los topes tmpfs ya
   cambiados en `src/init.c` y `src/sistema.c` están solo en el código fuente;
   comprobar con instalaciones grandes que `/tmp`, `/dev/shm` y la capa Arch no
   se queden cortos antes de desplegarlos.

## Criterios para llamarlo independiente

- El dueño puede revisar, descargar e instalar una actualización completa desde
  la interfaz, con autenticación clara y sin escribir comandos de root.
- Una descarga cortada, falta de espacio o pérdida de energía no deja el único
  sistema inutilizable; se conserva una imagen conocida y un camino de retorno.
- Los datos personales sobreviven a reinstalar/actualizar el sistema y se puede
  restaurar una copia desde un USB de rescate.
- Las instalaciones detectan disco ausente, errores ext4, poco espacio y
  problemas de red antes de modificar el sistema.
- La versión estable pasa pruebas de arranque, escritorio, NVIDIA, audio,
  USB, Heroic/GOG Cyberpunk, instalación grande, actualización y rollback en
  QEMU y en el PC real.
- Cada versión tiene notas, hashes/firma, lista de paquetes y una guía para
  resolver fallos sin depender de un tercero.
- La imagen publicada se puede compilar desde recetas y fuentes aprobadas sin
  usar repositorios, paquetes ni herramientas de actualización de Arch.
- Una generación ya publicada puede reconstruir de forma repetible la siguiente
  desde el taller ULTRA; el proceso de bootstrap y sus límites están anotados.
- Las mejoras de velocidad se comparan con una medición base y conservan un
  kernel/imagen de recuperación.

## Orden recomendado de trabajo

1. Apagar y reparar `/juegos` fuera de línea; verificar SMART y rescatar datos.
2. Corregir la conexión Ethernet y confirmar el registro exacto del fallo de
   Heroic cuando el almacenamiento esté sano.
3. Definir y construir el canal estable con kernel no `-rc` y una ruta de
   recuperación probada.
4. Fijar la clave pública oficial, publicar el primer Release firmado y añadir
   ranuras A/B con reversión de arranque. El estado del paquete y los comandos
   de publicación/descarga están en [ACTUALIZACIONES-FIRMADAS.md](ACTUALIZACIONES-FIRMADAS.md).
5. Elegir autenticación de tareas administrativas y entregar la experiencia de
   instalar aplicaciones de usuario sin privilegios.
6. Automatizar copias, salud, informes, prueba de restauración y USB de rescate.
7. Validar toda la ruta en la máquina real antes de activar actualizaciones
   automáticas. Empezar con descarga automática y confirmación para aplicar;
   considerar aplicación sin intervención solo después de probar rollback.
8. Cuando disco y canal estable estén resueltos, iniciar la base fuente propia
   en una rama de laboratorio; no sustituir todavía el sistema personal.

### Respaldo: integridad v2 (pendiente de imagen Linux)

- El respaldo nuevo se comprueba con GNU tar y SHA-256; los datos y el
  manifiesto se sincronizan antes de rotar copias anteriores.
- Un tar incompleto (por ejemplo cambios de partida durante la copia), un
  hash incorrecto o una copia que omite archivos por presupuesto no retira
  respaldos anteriores. La restauración verifica primero y extrae en
  una carpeta nueva; no sobrescribe la partida original.
- \`ultra-respaldo verificar ARCHIVO\` distingue copias verificadas de archivos
  antiguos sin hash original.
- Pruebas de Windows: 8 ejecutadas (incluye GNU tar real); dos pruebas de
  bloqueo y restauración integral dependen de Linux. Pendiente QEMU y
  reconstrucción EROFS; no se ha modificado el sistema instalado.
