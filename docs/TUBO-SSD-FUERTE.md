# TUBO SSD 0.2 - perfil fuerte (28 dic 2026)

## Evidencia fisica, no simulacion

Informe Hyprland de 27 dic 23:27:50 Lima, 121 instantaneas de recursos.
- sda: Kingston A400 SATA, disco de /juegos segun inventario previo.
- PSI global IO some avg10 maximo 84.40%; full maximo 69.69%. No son FPS.
- Todas las 121 instantaneas conservan mq-deadline, read_ahead 128 KiB,
  dirty_background_ratio=10, dirty_ratio=20 y dirty_bytes=0.
  No acreditan uso de TUBO durante las muestras.
- Entre la primera y ultima lectura del contador de sda: 1606.94 MiB leidos,
  5945.74 MiB escritos; media acumulada por operacion 9.84 ms lectura y
  1382.81 ms escritura. Son del disco entero, no de un juego ni latencia
  de NAND; las peticiones concurrentes acumulan espera.
- Limite duro de memoria: memory.events max=1955170, oom=0,
  oom_kill=0. El reclaim de la sesion es otra hipotesis, no causa probada.
  No se eleva el techo ni se activa swap en SSD por intuicion.

## Politica candidata

Perfil opt-in `ultra io probar tubo-fuerte 120` en consola privilegiada.
Kyber; peticiones maximo 128 KiB (conserva limite inferior), lectura
anticipada 256 KiB, dirty background 32 MiB y dirty 128 MiB. Esto busca
reducir la espera causada por escrituras de larga duracion, sin limitar
el caudal por MB/s. Puede reducir throughput o aumentar CPU: medir.
El perfil tubo previo (64/256 MiB, sin cambio de read_ahead) no cambia.
El perfil carga (512 KiB anticipados) sigue disponible.

Todas las pruebas producen resumen JSON durante ventana de 30/60/120 s:
delta PSI, memoria y contadores del disco identificado, bytes leidos y
escritos, P95 de medias por ventana y cola. Una muestra/s, sin daemon ni
escaneo de procesos. No es P95 de solicitudes individuales. Si falta un
contador, no informar cero; no se mide FPS o carga de partida directamente.
La restauracion comprueba cada parametro; una senal normal no interrumpe
escrituras. SIGKILL no permite rollback; reinicio restituye arranque.
No cambiar firmware, TRIM, flush, cache, filesystem, datos o Grafito.

## Ensayos

Comparar tres repeticiones de `ultra io probar base 120`, `ultra io probar
tubo 120`, `ultra io probar tubo-fuerte 120` con misma carga del juego,
anotar tiempo de carga y medir frametime aparte. No limpiar caches ni
hacer pruebas destructivas. Ventana sin operaciones no prueba rendimiento.
No proclamar mejora al metal sin comparacion; conservar el perfil ganador.

Windows: 25 pruebas I/O + una omitida (sysfs Linux), 10 latencia.
QEMU Linux: 26/26 I/O, 10/10 latencia; CLI rechaza usuario sin privilegio
y disco virtual no identificado, telemetria /proc real aprobada.
Laboratorio: build/io-qemu-20261228-032436/serial.log.
Base instalada SHA256 3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d.
No se modifica A:.

Referencias: https://docs.kernel.org/admin-guide/sysctl/vm.html
y https://docs.kernel.org/6.16/admin-guide/abi-stable.html .

## Imagen verificada

Candidata 2960867328 bytes (igual tamano), SHA256 ef670e91c2fb5c6c8022a12bf18055649c2f75f0c2dfbf93cc9f045f2e8d7a5b.
168915 entradas intactas por comparacion de contenido, metadatos, xattrs, enlaces;
solo ultra-io-perfil cambia. Arranque independiente en QEMU y tres mediciones reales
/proc de vda; guarda de /juegos rechaza el dispositivo virtual.
No es un benchmark fisico. Evidencias en evidencias/tubo-fuerte-20261228.
