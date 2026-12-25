# ULTRA: latencia de E/S del SSD SATA — 25 dic 2026

## Evidencia del equipo

- Kingston A400 SA400S37480G, 480103981056 bytes (937703088 sectores de 512 B).
  Firmware S3501103; 40 °C y 16065 horas según Windows. Estado Healthy.
  No se exponen contadores de error de lectura/escritura de esa unidad; ausencia de
  dato no equivale a cero. No se observaron eventos 7/51/129/153/157 del
  subsistema de almacenamiento en el filtro de tres días.
- Informe físico ULTRA (24–25 dic): ata5 negocia SATA a 6,0 Gb/s; sda
  no rotacional, read_ahead_kb=128, opciones de scheduler `none [mq-deadline] kyber`.
  TRIM anunciado (discard_max_bytes=2147450880); no acredita ejecución de TRIM.
- VM: dirty_background_ratio=10, dirty_ratio=20, bytes=0.
  Son porcentajes de RAM elegible para escritura pendiente, no límites de velocidad,
  ocupación física ni porcentaje de rendimiento del SSD. A mayor memoria elegible
  puede acumularse mayor volumen de páginas dirty.
- En Windows: 95,31 ms de escritura media durante copia a A: en Disk0; cola máxima 1.
  No es una latencia máxima individual ni se anotó tirón en esa captura. El mismo
  disco contiene /juegos. NVMe C: 0,22 ms escritura media durante esa misma ventana.
  Ver AUDITORIA-RAM-2026-12-25.md.

## Hipótesis y experimentos

El objetivo es rendimiento útil: permitir transferencias completas cuando no
compiten con tareas interactivas, sin acumular esperas innecesarias ni perder
integridad. No se cambia la partición, no se formatea, no se ejecuta discard
sobre el dispositivo crudo, no se altera cache/FUA/barriers ni se actualiza firmware.

| Perfil | Scheduler | Dirty background / foreground |
|---|---|---|
| base | original | original |
| kyber | kyber | original |
| escritura | original | 64 MiB / 256 MiB |
| combinado | kyber | 64 MiB / 256 MiB |

Los valores en bytes son hipótesis iniciales de ensayo, no valores universales ni
límite permanente de RAM o del ancho de banda del SSD. Se aplican globalmente;
comparar posibles regresiones en escrituras y CPU. Kyber ya existe y tiene objetivos
de latencia; no cambiamos sus objetivos por intuición. BFQ no aparece en las opciones
del arranque físico: evaluarlo después si se compila el soporte. La prioridad es
latencia P95/P99 de una escena reproducible y tiempos de frame reales, no únicamente
MB/s. Las medias de muestras del medidor no equivalen a percentiles de solicitudes.

- `ultra io estado`: lectura de política, identidad del disco y WBT si existe.
- `ultra io probar PERFIL 60`: requiere consola privilegiada; verifica que /juegos
  sea una única partición ext4 RW directa, enlaza major/minor con sysfs, exige el
  modelo, tamaño, SSD y disco escribible conocidos. No concede privilegios.
  Bloquea pruebas simultáneas y restaura valores previos tras 30/60/120 segundos
  o SIGINT/SIGTERM/SIGHUP. Un SIGKILL no permite restaurar; el reinicio restablece
  los valores de arranque. Si una restauración falla, emite error explícito.
- Ejecutar `ultra latencia guardar` antes de cambiar juego/Brave; misma escena y
  ajustes, 3 repeticiones por perfil. Anotar cuándo ocurre un tirón.
  Evitar instalaciones, actualizaciones y pruebas destructivas simultáneas.
- Extensión del medidor: bytes dirty/writeback, transacciones de flush y descarte
  (cuando existan), media de cola y operaciones en curso. Sin valores inventados
  ante contador ausente, reiniciado o dispositivo sustituido.
- Criterio de promoción: menor P95/P99 de tiempos de frame y latencia de muestras
  de lectura/E/S, sin aumentar OOM, errores de archivo, presión CPU o pérdidas de
  throughput sostenido relevantes. Mantener base si no se demuestra ventaja.
- TRIM: comprobar primero soporte y espacio libre de /juegos, programar cuando
  no se juega si procede. No trim global ni tocar datos de Windows. SMART de SATA
  no completo en Windows; consultar atributos de fiabilidad y, si está disponible,
  Kingston SSD Manager oficial o smartctl de solo lectura.

## Fuentes primarias

- https://docs.kernel.org/6.6/block/kyber-iosched.html
- https://docs.kernel.org/7.2/block/deadline-iosched.html
- https://docs.kernel.org/admin-guide/sysctl/vm.html
- https://docs.kernel.org/admin-guide/iostats.html
- https://docs.kernel.org/admin-guide/abi-stable.html
- https://docs.kernel.org/admin-guide/cgroup-v2.html
- https://docs.kernel.org/next/block/bfq-iosched.html
- https://github.com/axboe/fio/blob/master/HOWTO.rst
- https://www.kingston.com/es/support/technical/products/sa400
- https://www.kingston.com/es/ssd/a400-solid-state-drive

## Validación y despliegue

Pruebas de política y rollback con fixtures de sysfs; validación de telemetría
100 ms en Linux QEMU aislado sobre imagen GPT existente, sin discos físicos.
El código se integra en los constructores, sin cambiar la política de arranque.
No se modifica A: ni se declara el perfil vencedor hasta validar al metal.
La imagen anterior sigue activa; no se elimina ningún respaldo para hacer espacio.
