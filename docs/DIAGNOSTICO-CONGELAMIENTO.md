# Congelamientos y lentitud en ULTRA

Revision del codigo y los informes disponibles, 2026-12-15. El congelamiento
confirmado por el usuario ocurre en ULTRA iniciado en el PC, no en QEMU.
Todavia no hay una captura hecha durante ese incidente; por eso las causas de
abajo son hipotesis priorizadas, no un diagnostico cerrado.

## Lo que muestra el proyecto

- La base Arch se monta como EROFS de solo lectura con una capa escribible en
  tmpfs, `/run/arch-capa` (`src/sistema.c`). Archivos creados o paquetes
  instalados dentro de `/arch` usan RAM y los cambios se pierden al reiniciar.
  La construccion que incorpora paquetes es `scripts/build-baseline.sh`.
- El codigo ahora limita `/tmp` al 10 %, `/run` al 5 %, `/dev/shm` al 10 % y
  la capa temporal de Arch al 25 % de la RAM (`src/init.c`, `src/sistema.c`).
  Linux permite que cada tmpfs sin `size=` crezca por defecto hasta el 50 % de
  la RAM; coordinar los cuatro topes evita que esos maximos se acumulen sin
  control. [Documentacion de tmpfs](https://docs.kernel.org/next/filesystems/tmpfs.html).
  El cambio afecta a ULTRA despues de reconstruir e instalar una nueva imagen.
- La sesion grafica tiene un techo cgroup calculado como RAM total menos una
  reserva entre 512 MiB y 2 GiB (`ultra-preparar-limites`). El informe del PC
  guardado en octubre registro 16 GiB de RAM y ninguna swap ([informe](CPU-RAM-SSD.md));
  no es una lectura de la sesion actual. La reserva reduce el riesgo para
  procesos de la sesion, pero no demuestra que toda la memoria temporal del
  sistema este controlada.
- `/juegos/usuarios/ultra` es el home persistente descrito por el README. Si
  `/juegos` no monta, el escritorio puede usar un home temporal en RAM. Conviene
  comprobar el montaje antes de instalar o guardar archivos grandes.
- El informe actual del PC tambien registra Ethernet a 100 Mb/s en una tarjeta
  que admite 1000 Mb/s. El limite teorico es 12,5 MB/s antes de gastos de
  protocolo; revisar cable, puerto y autonegociacion. [Informe de red](RED-RENDIMIENTO.md).
- El PID 1 de ULTRA es propio, no systemd. `systemd-oomd` requiere systemd,
  cgroups v2 y PSI, asi que no se debe recomendar activarlo sin cambiar la
  arquitectura. La [documentacion de systemd-oomd](https://www.freedesktop.org/software/systemd/man/257/systemd-oomd.service.html)
  tambien recomienda swap para que su reaccion ante presion de memoria sea mas
  eficaz.

## Hallazgo del informe actual del PC

- El informe exportado el 15 de diciembre de 2026 muestra `/juegos` montado en
  ext4 con **122 GiB disponibles**, por lo que el espacio libre no parece ser
  el bloqueo actual de la instalacion.
- Los metadatos ext4 de `/juegos` dicen `clean with errors`, con **13 errores**;
  el ultimo se registro el 15 de diciembre durante `ext4_journal_check_start`.
  Cyberpunk esta configurado para usar `/juegos`, asi que es una pista relevante
  para la instalacion fallida y las demoras, aunque no demuestra por si sola la
  causa del error de Heroic.
- Los registros revisados no muestran un OOM ni un error NVIDIA Xid. El respaldo
  contiene la configuracion de Cyberpunk, pero no el registro de la instalacion
  fallida; el log de redist GOG solo indica `Nothing to do`.
- Para el fallo de Cyberpunk en Heroic/GOG aun falta el registro de esa
  instalacion. Heroic indica que el log de juego se abre desde la pagina del
  juego, **Tools > Latest Log**; para la version nativa/AppImage tambien guarda
  logs de juego bajo `~/.config/heroic/GamesConfig`. Sin ese log no se puede
  atribuir el fallo al kernel, Wine/Proton, Heroic o al disco. Revisar y ocultar
  datos personales del registro antes de compartirlo. [Guia oficial de
  diagnostico Heroic](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/wiki/Troubleshooting).
- El resumen de salud marca la RAM como normal en esa sesion, pero detecta que la
  red Ethernet negocio a **100 Mb/s** aunque la tarjeta admite 1000 Mb/s. Eso
  limita las descargas a unos 12,5 MB/s como maximo teorico, antes de gastos de
  protocolo; conviene comprobar el cable y el puerto del router/switch.
- El informe no incluye una lectura SMART de la unidad; con estos datos no se
  puede confirmar ni descartar un problema fisico del disco.
- Hasta comprobar el sistema de archivos, evita descargar, actualizar o instalar
  juegos en `/juegos`. **No ejecutes `e2fsck` mientras `/juegos` este montado**:
  la guia de Arch advierte que, en general, no es seguro revisar asi un sistema
  ext4 [e2fsck(8)](https://man.archlinux.org/man/e2fsck.8.en). La comprobacion y
  reparacion deben hacerse desde un USB/rescate con esa particion desmontada,
  despues de guardar los archivos importantes. La reparacion modifica el disco;
  primero hay que confirmar el dispositivo correcto y revisar la salida de una
  comprobacion sin reparaciones.
- El codigo fuente ahora impide montar `/juegos` para escritura si `dumpe2fs`
  reporta errores y detiene el lanzador si ext4 ya se remontó en solo lectura.
  Tambien solicita `errors=remount-ro` al montar. Requiere reconstruir e instalar
  una imagen para proteger el PC; no repara la particion automaticamente.
- El lector del kernel ahora reconoce bloqueos soft/hard, tareas atascadas,
  RCU stalls, fallos del kernel, limites termicos y errores de almacenamiento.
  Guarda un resumen acotado en `/datos` solo cuando el supervisor confirma que
  ext4 esta limpio, y evita duplicados entre el anillo actual y eventos ya
  guardados. La imagen instalada necesita reconstruirse para recibirlo. No puede
  rescatar un evento si el equipo se congela antes de que Linux lo registre y lo
  escriba; para eso se debe evaluar pstore/ramoops.

## Hipotesis que hay que separar

| Sintoma | Senal util |
|---|---|
| RAM agotada / OOM | Aumentan PSI de memoria, swap/page faults u `oom_kill`; baja `MemAvailable` |
| `/arch` o temporales creciendo | Aumentan uso de tmpfs y presion de memoria durante la instalacion |
| Disco ocupado o con errores | PSI de E/S, espera de bloque, procesos en estado D, errores del kernel o poco espacio |
| Enlace o mirror lento | Velocidad negociada, tasa real, retransmisiones y mirror usado |
| GPU/compositor | La imagen se congela pero el resto del sistema sigue respondiendo; eventos NVIDIA/Xid |
| Kernel o equipo totalmente bloqueado | No responde teclado/red; se necesita conservar registros del kernel entre reinicios |

PSI registra el tiempo que las tareas esperan por CPU, memoria o E/S; un valor
aislado no identifica la causa. [PSI del kernel](https://docs.kernel.org/accounting/psi.html).

## Captura segura en el PC

1. Antes de repetir una operacion lenta, confirma en **Sistema > Salud** que
   `/juegos` esta montado y que hay espacio libre.
2. Para una captura de 30 segundos, abre una terminal y ejecuta:

   ```bash
   ultra-incidente medir instalacion
   ```

   Cuando aparezca el aviso, inicia una sola tarea (descarga, instalacion o
   apertura de archivos). Para algo que tarda mas, **Super+F11** inicia el
   observador de la sesion; las muestras se exportan al cerrar el escritorio.
3. Si vuelve a trabarse pero aun responde, pulsa **Super+Shift+I** para guardar
   el incidente. Tras un reinicio, revisa `~/.cache/ultra/incidentes/` y los
   informes exportados en `A:\ULTRA\informe`.
4. Antes de compartir un informe, revisalo; puede incluir nombres de archivos,
   rutas locales y datos de la sesion. No mandes `build/` entero.

Anota tambien si solo se congela la pantalla o todo el PC, que estabas
instalando, tamano del paquete, tiempo, espacio libre, perfil de kernel
(`generico`/`pc`) y si el problema se repite con una tarea pequeña.

## Siguiente trabajo para dejarlo robusto

1. Reconstruir e instalar una imagen con los topes temporales, y comprobar en el
   PC que escritorio, Heroic, juegos y tareas grandes siguen teniendo espacio.
2. Leer una captura reciente de recursos y del evento del kernel antes de
   evaluar zram/swap. El cambio de los topes no demuestra por si solo que se
   haya eliminado la causa del congelamiento.
3. Verificar la configuracion efectiva de pacman y la lista de mirrors en el PC.
   Arch recomienda paralelizar las descargas con `ParallelDownloads` y mantener
   mirrors actualizados; la velocidad del mirror y el enlace local siguen
   imponiendo el techo. [pacman.conf](https://man.archlinux.org/man/pacman.conf.5),
   [guia de mirrors](https://wiki.archlinux.org/title/Mirrors).
4. Evaluar zram/swap tras confirmar soporte del kernel y medir la carga. No
   cambiar swappiness, activar zram y modificar mirrors todo en una vez.
5. Para un bloqueo completo, investigar `pstore`/`ramoops`: puede conservar
   mensajes del kernel para leerlos en el siguiente arranque si el kernel y el
   firmware lo soportan. [Registro persistente pstore](https://docs.kernel.org/7.3/power/shutdown-debugging.html).

El limite de tmpfs ya esta ajustado en el codigo fuente, pero todavia no esta
en la imagen instalada: requiere reconstruccion y despliegue. No se atribuye el
congelamiento a esa causa sin una captura actual y una reproduccion de la tarea.
