# ULTRA: carga de juegos con Hyprland (27 dic 2026)

Grafito queda congelado en 0.57 Experimental; Hyprland se usa en el día a día.
No se toca compositor, kernel, driver, reloj, memoria máxima, datos ni EFI.

## Evidencia física

Informe de Hyprland, cierre limpio 10:53:52 Lima, SHA-256
97bcd5f917a1813776fff5e9e0b95f97ec9ea982d8667b7f6b3fe547dea4bb71.

- /juegos: ext4 en sda3, 407 GiB informados, 276 GiB usados, 128 GiB
  disponibles (69%). SATA 6 Gb/s; scheduler mq-deadline, read-ahead 128 KiB.
- PSI global E/S avg10 76,29% some / 70,88% full y sesión
  85,13% / 80,39%. PSI global CPU/memoria avg10 some 0,00.
  Es la ventana al final de sesión: no equivale a una medición de la carga
  de una partida determinada.
- 120 muestras, 119 completas, 117 intervalos calculables del disco
  sda de hasta 15 s según scripts/recursos_intervalos.py.
  A las 09:54:36 Lima, intervalo 7,08 s: 65 escrituras completadas
  con espera media acumulada por operación 7.411,9 ms, 2 lecturas
  con media 5.773,5 ms; escritura 6,34 MB/s, cola media 71,16,
  PSI global E/S 80,48%. Los tiempos pueden abarcar intervalos y
  no son percentiles ni latencia física aislada del flash. Otras
  ventanas tuvieron medias máximas 11.769 ms escritura y 6.722 ms lectura.
- memory.max=15.650.930.688 B, pico=15.653.634.048 B,
  1.416.200 eventos max, 0 oom/oom_kill, 0 eventos high. El límite
  activa reclaim; no equivale a 1,4 millones de cierres o fallos.
  memory.stat file=12.237.950.976 B, anon=2.566.987.776 B
  (contadores observados no atómicos), 28.810 refaults file.
- Ext4 limpio; no aparecen resets/error de E/S en el filtro del dmesg
  exportado. No descarta desgaste, GC/caché del SSD, ni otro cuello.

Hipótesis: descargas/instalaciones y sus escrituras, cola del SSD y reclaim
de caché compiten con lecturas. Separar carga fría/caliente y Proton/shaders.
Verificar primero sin descargas, luego reproducir carga mixta. No borrar
compatdata, shadercache, caché de Steam ni partidas.

## Candidatos

Se conservan los perfiles base, kyber, escritura y combinado ya existentes.
Se añaden dos ensayos temporales y acotados en ultra-io-perfil:
- lectura: read_ahead_kb=512, mismo scheduler y writeback.
- carga: 512 KiB + dirty_background_bytes=64 MiB y dirty_bytes=256 MiB,
  mismo scheduler. Preferir probar primero escritura por la evidencia de cola;
  lectura anticipada puede empeorar lecturas dispersas, por eso no se fuerza.

Los umbrales dirty no limitan la RAM total ni el ritmo de descarga; son
umbrales de writeback (globales). Se valida identidad física de /juegos,
permisos, valores y rollback, con cambios temporales y restauración incluso
por fallo parcial. No tocar caché del dispositivo, flush, FUA, TRIM o
firmware. No escribir en A:.

Documentación oficial:
https://docs.kernel.org/admin-guide/sysctl/vm.html
https://docs.kernel.org/admin-guide/abi-stable.html

## Prueba y criterio de promoción

Con el ULTRA ya instalado se puede comparar el perfil actual y escritura
(ultra io probar escritura 120 en consola privilegiada, no otorgar root
automáticamente). Repetir misma partida y ajustes 3 veces, cronometrar
desde pulsar cargar hasta control del personaje, guardar ultra latencia
guardar y tiempos MangoHUD; registrar con descarga parada y con carga
mixta controlada. No vaciar cachés del sistema. Comparar cold/warm
por separado, no confundir latencia media con p99. Si la velocidad no
mejora, no promover el perfil. Si persiste SSD con espera de segundos
sin descargas, investigar SMART y ruta física sin operaciones destructivas;
evaluar mover un juego a NVMe solo con autorización.

Validado en QEMU aislado: 14/14 pruebas de política/restauración y 10/10
de latencia, rechazo de dispositivo y usuario no autorizados, telemetría
real en guest. build/io-qemu-20261227-114523/serial.log.
No es resultado de rendimiento del Kingston real; los perfiles nuevos
aún no están desplegados, tampoco se ha decidido un default.

## Perfil TUBO: troceado y contrapresión (11:50)

- trozos: si max_sectors_kb es mayor que 128 KiB, limita el tamaño de
  petición al dispositivo a 128 KiB. Si ya es menor, lo conserva;
  verifica también max_hw_sectors_kb. El bloque Linux realiza el troceado
  al construir solicitudes; no se corta ni modifica ningún archivo.
- tubo: combina ese límite, Kyber (planificador con control de colas) y
  umbrales de writeback 64/256 MiB. No cambia read-ahead, ni mantiene un
  proceso de polling. Kyber debe estar disponible, si no se rechaza el
  ensayo antes de escribir. No garantiza un SLA por petición ni aumenta
  el ancho de banda físico. Frente a lecturas aleatorias, una cola más
  pequeña puede ayudar; para secuenciales grandes puede perder rendimiento.
- Duración 30/60/120 s, identidad SATA validada y rollback; si no se
  verifica el límite actual y de hardware, no toca scheduler ni VM.
  Probar trozos separado de tubo y escritura para medir causalidad.
  No habilitar permanentemente sin comparar tiempos de carga reales.
- 20/20 tests de política en Linux QEMU (incluyendo SDK simulado de
  sysfs, fallos de escritura y acción, límite anterior menor y rechazo
  de hardware no identificado), 10/10 de latencia. Log:
  build/io-qemu-20261227-114943/serial.log. No prueba rendimiento físico.

Referencias: https://docs.kernel.org/block/kyber-iosched.html y
https://docs.kernel.org/admin-guide/abi-stable.html (max_sectors_kb,
max_hw_sectors_kb). El planificador preserva la protección de escrituras.

### Verificación física adicional desde Windows (11:54 Lima)
Kingston SA400S37480G: Healthy/OK, 38 °C, 16.087 horas, latencias máximas
reportadas por el proveedor 4 ms lectura y 41 ms escritura en esta consulta;
contadores de errores no disponibles (no equivale a cero). A: FAT32 Healthy/OK,
26,65 GB libres. Filtro reciente de eventos de disco no devolvió registros.
No es un ensayo equivalente a la instalación de Steam bajo Linux, ni descarta
GC/caché del dispositivo. No se ejecutó CHKDSK, TRIM, ni prueba de escritura.
