# OOM nativo y presion de memoria durante juegos

Informe fisico del 24 de diciembre de 2026: kernel PC 7.3.0-rc7,
RTX 3060 y sesion Hyprland. El cgroup de usuario registraba 39.102
eventos jerarquicos memory.high, max=0, oom=0, oom_kill=0 y
sock_throttled=5.274. El limite blando era 13.146.783.744 bytes; el duro
14.607.536.128 bytes. Son acumulados de la sesion y sus subgrupos,
no una medicion simultanea con el microtiron ni un diagnostico causal.

El kernel ya cuenta con OOM nativo. ULTRA deja de imponer el limite
blando automatico del 90% de la sesion (memory.high=max), conservando
memory.max y la reserva de RAM del sistema. Los limites manuales de
aplicaciones no cambian. Se configura memory.oom.group=0 para no exigir
la muerte atomica del grupo, y se solicita la politica normal del kernel
(panic_on_oom=0, oom_kill_allocating_task=0); una imposibilidad de aplicarla
se informa. No hay daemon nuevo ni envio de SIGKILL por telemetria.
El limite duro puede cerrar procesos si se agota, como antes.

Comando de escritorio: `ultra oom`. Informa OOM global, eventos
jerarquicos/locales, limites y PSI global y de sesion (CPU, RAM, E/S).
La salida se incluye en el informe GPU; una lectura ausente es NA.
El semaforo distingue cierres, presion por limite y ausencia de datos.

Prueba siguiente: dos sesiones comparables en Dota 2 o Dying Light 2,
mismos ajustes/FPS y escena, medir tiempos de cuadro p95/p99 y deltas
PSI, eventos locales/jerarquicos, GPU y E/S. Un descenso de high sin
mejorar el tiempo de cuadro no acredita arreglar el microtiron.
No cambiar scheduler ni matar juegos sin evidencia.

La modificacion requiere reconstruir la imagen e instalarla; la
verificacion de fixtures no acredita una prueba de OOM ni FPS fisicos.
Referencias: https://docs.kernel.org/admin-guide/cgroup-v2.html
y https://docs.kernel.org/accounting/psi.html.

## Captura de latencia y modo juego

En el escritorio, antes de reproducir el tiron, ejecutar
`ultra latencia 30 > ~/latencia.jsonl`. Duraciones 10, 30 y 60 s,
muestras de 100 ms como minimo, tiempo monotono real, sin recorrer
procesos ni consultar NVIDIA por muestra. Incluye PSI global y de
sesion, deltas VM y OOM, CPU por hilo e interrupciones en /proc/stat,
y MemAvailable. CPU full global no se interpreta. Los contadores
ausentes o reiniciados no se restan ni se inventan. Comparar con los
tiempos de cuadro de MangoHud; no confundir CPU ocupada con la espera.
El modo juego reconoce tambien clases nativas de Dota 2 en pantalla
completa, conserva navegadores y ventanas normales; un fallo de
activacion ya no se registra como exito. La clase real depende del
compositor y debe comprobarse en el PC. Banco OOM de QEMU ampliado:
comprueba politica efectiva y cierre del hijo aislado, no del
escritorio. No ejecutar el banco sobre el PC fisico.

## Banco QEMU ejecutado (24 de diciembre)

La base PC y su kernel coincidieron por SHA-256 con la instalacion del
usuario; se arranco la copia en snapshot con 2 vCPU y 3 GiB, sin red ni
discos fisicos. Se cargaron los scripts de 97480f6 en la capa temporal
y se verificaron techo no ampliable por UID1000, cuota CPU, pidfd y
OOM de un consumidor sintetico de 64 MiB. Resultado: oom_kill=1,
oom_group_kill=0, high=0 en el grupo de sesion; el controlador y el
runner sobrevivieron. Ultra latencia registro 98 intervalos en 10 segundos.
El banco es reproducible con scripts/probar_oom_qemu.py; necesita una
imagen GPT de laboratorio y kernel dentro de build. No usar un disco
fisico. Esto valida politica y herramientas, no FPS ni la imagen
EROFS repaquetada.

La nueva imagen PC EROFS (2.912.423.936 bytes) se reconstruyo sobre la
base comprobada, con el mismo kernel y compresion LZ4HC. fsck.erofs
correcto, siete archivos empaquetados comparados y SHA-256 de exportacion
02fecf08756f9f95b88db127d875a3f31a53ffe7ecc2d94bff75654e048870c6.
Se arranco la nueva imagen dentro de un GPT sintetico; las siete huellas
instaladas coincidieron con el checkout. El banco OOM/CPU y las 98 muestras
de latencia volvieron a pasar, sin parchear los binarios empaquetados.
Comando de reproduccion (la imagen y EFI deben estar en build):
python scripts/probar_oom_qemu.py --erofs build/oom-pc/entrega2/sistema-pc.erofs --installed
A: no fue modificado. Falta verificar la sesion grafica y el juego en el PC.

## Scheduler e I/O: segunda ronda

El muestreo v2 añade cpu.stat del cgroup (cuotas y estrangulamientos),
estadísticas schedstat por CPU si el kernel ya las tiene habilitadas,
y lecturas/escrituras, tiempo medio por operación completada y bytes
por dispositivo físico. No confunde tiempos agregados con latencia
de un fotograma ni suma capas del mismo disco. Reinicios de contadores,
cambio major/minor, versión schedstat desconocida o datos ausentes se
omiten. No habilita schedstats a escondidas ni cambia el scheduler.

Tras una captura `ultra latencia 30 > ~/latencia.jsonl`:
`ultra latencia analizar ~/latencia.jsonl` produce resumen JSON con
percentiles de muestras, máximos, eventos acumulados y cobertura.
El archivo se lee de forma acotada (16 MiB, 601 intervalos).
Comparar con el mismo recorrido de juego y datos de tiempo de cuadro
de MangoHud. No atribuir los tirones a un solo contador.
Referencias: https://docs.kernel.org/scheduler/sched-stats.html
https://docs.kernel.org/block/stat.html y
https://docs.kernel.org/admin-guide/cgroup-v2.html.
