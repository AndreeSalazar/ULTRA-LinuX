# TUBO 0.3: radar y carril WBT (laboratorio)

## Separacion de responsabilidades

1. **Dispositivo:** cola blk-mq, scheduler y tiempo acumulado por operacion,
   bytes, flushes, in-flight y PSI de la E/S. No confundir PSI global con
   ocupacion SATA, ni las medias de muestras con latencia p95 de solicitudes.
2. **Lectura:** read_ahead es especulacion de paginas; 512 KiB puede ayudar
   a lectura secuencial pero malgastar RAM y trabajo en lectura aleatoria.
   max_sectors_kb acota peticiones del bloque, no cambia la velocidad NAND.
3. **Escritura:** dirty_background_bytes despierta writeback y dirty_bytes
   limita acumulacion por escritores; no son limites de velocidad del SSD.
   No tocar barreras, flush ni escribir directamente en disco.
4. **Memoria:** el limite memory.max de la sesion contabiliza tambien cache
   de archivos. Refault_file y pgscan del cgroup ayudan a detectar lectura
   repetida por reclaim, incluso si la PSI global de memoria parece baja.
   No elevar memoria.max automaticamente ni borrar cache para ganar un test.
5. **Aislamiento:** cgroup io.stat, si el controlador existe, identifica bytes
   de la sesion por major:minor, no por juego; io.max e io.weight se ensayaran
   solo despues de comprobar topologia y atribucion de escrituras. El preparador
   actual habilita cpu, memory, pids, no habilita io; no asumir que existe.
   No migrar Steam ni sus procesos sin contratos de identificacion.
6. **Hardware:** identificar por particion, modelo y tamano, observar profundidad
   de cola y nr_requests por separado. No modificar firmware, SMART, TRIM,
   extensiones NCQ ni configuraciones de Windows en esta fase.

## Avance aplicado a codigo

- `ultra io radar 60`: ventana sin privilegio de escritura ni modificaciones.
- `ultra io probar tubo-wbt 120`: alternativa independiente a Kyber/TUBO fuerte.
  Conserva mq-deadline y todos los limites VM, y ensaya WBT (writeback
  throttling) con objetivo de lectura de 2000 us. Si ya esta mas estricto
  lo conserva; si no esta disponible o no se confirma mq-deadline, rechaza.
  Restaura exactamente el WBT anterior, tambien si falla la accion.
  No es una garantia de latencia fisica. El WBT puede reducir caudal de escritura.
- Radar y ensayos miden una vez/s, calculan media ponderada por operaciones,
  memoria anon/file/dirty/writeback, refaults, reclaim, io.stat del dispositivo
  seleccionado. Los contadores ausentes, reiniciados o cgroups recreados no
  se inventan; se indica numero de intervalos validos. No hay servicio residente.
- `ultra io estado` informa tamano de peticion, WBT, nr_requests y profundidad
  del dispositivo cuando se encuentran expuestos.
- No se cambia la imagen A:, ni se sobrescribe la candidata TUBO 0.2 ya validada.

## Referencias primarias

- PSI https://docs.kernel.org/accounting/psi.html
- Kyber https://docs.kernel.org/block/kyber-iosched.html
- Cola https://docs.kernel.org/block/queue-sysfs.html
- ABI WBT https://docs.kernel.org/6.16/admin-guide/abi-stable.html
- Cgroups https://docs.kernel.org/admin-guide/cgroup-v2.html
- VM https://docs.kernel.org/admin-guide/sysctl/vm.html
- Contadores https://docs.kernel.org/admin-guide/iostats.html

## Regla de promocion

Repetir misma escena y misma instalacion/carga tres veces. Comparar base,
tubo-fuerte y tubo-wbt por tiempo de carga real, latencia media de E/S,
PSI, bytes, refaults y frametime. Ensayos con ausencia de I/O no acreditan
rendimiento; no mezclar perfiles ni bajar limites a ciegas.

## Validacion

33/33 pruebas de politica y radar, 10/10 pruebas de latencia en QEMU Linux.
Kernel invitado: cpuset cpu io memory hugetlb pids rdma misc disponibles;
radar real de 3 intervalos con memoria.file=44130304 B, io.stat vda presente
y sin operaciones en esa ventana. La raiz del cgroup no informa memory.max
ni memory.current en ese ensayo, se mantienen nulos. No prueba rendimiento
ni disponibilidad del controlador en la sesion fisica.
Registro: evidencias/tubo-radar-20261228/serial.log.

## Propuesta posterior de Eddi: RAM y SSD cooperativos

No hacer una reserva fisica fija de 1 GiB de RAM ni duplicar cache de Linux.
El techo de sesion ya deja hasta 1 GiB fuera para el sistema; no implica
reserva real ni una cache dedicada. Probar una precarga acotada hasta 1 GiB
de archivos realmente usados durante la carga (no todo el juego). Usar page
cache recuperable nativa y cancelar si MemAvailable, memory.current/max,
refaults, PSI de memoria o cola de disco indican presion. No usar mlock ni
RAM disk para partidas; no relajar durabilidad. Medir arranque frio/caliente
y bytes servidos; si precargar empeora carga inicial o expulsa paginas utiles,
descartar. Esto queda como siguiente ensayo, no implementado ni desplegado.

## Candidata de arranque 0.3

2960871424 bytes, +4096 respecto a la instalada; SHA256
6ce8ee5caaed9e80a3ab3fcd85f812efa1a3b756b8cd51f61d6e934c308f9c30.
Comparacion completa: 168915 entradas sin cambios, solo ultra-io-perfil.
Arranque QEMU independiente aprobado, medidas reales 3/3, identidad de disco
virtual rechazada. Preflight de instalacion con respaldo C exacto aprobado,
A: sin modificar. Conserva candidata 0.2 y no se promociona sin metal.
