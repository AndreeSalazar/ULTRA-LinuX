# Linux y el SSD: cronologia aplicada a ULTRA (28 dic 2026)

## Regla central

No reemplazar VFS ni la page cache, no desactivar flush, journal o barreras,
no convertir partidas a RAM disk, no imponer limites globales sin medir.
ULTRA orquesta mecanismos del kernel por identidad, carga y evidencia.

## Cronologia de mecanismos (fuentes primarias)

| Etapa | Innovacion | Aplicacion a ULTRA |
|---|---|---|
| 1999-2001, Linux 2.2/2.4 | Unificacion progresiva page cache y buffer cache para evitar copias de datos redundantes [1,2]. | Reutilizar cache nativa recuperable, no copiar archivos a RAM privada. |
| 2000s, ext3/ext4 | Journal, bloques agrupados, extents y delayed allocation [3,4]. | Mantener ext4 para juegos y preservar sus contratos de durabilidad. |
| 2000s-2026 | Consejos de acceso de archivos y readahead. FADV_WILLNEED pide precarga; desde 6.3 NOREUSE puede evitar contaminar cache [5]. | Precargar solo rangos observados, hasta 1 GiB de presupuesto; no garantizar residencia ni usar mlock. |
| 2013/14, 3.13 | blk-mq, varias colas software y hardware para paralelismo [6]. | No confundir profundidad software con NCQ; no crear otra cola duplicada. |
| 2015, F2FS | Filesystem pensado para flash, escritura tipo log, GC propio [7]. | Comparar en imagen/disco de laboratorio, nunca migrar /juegos a ciegas. |
| 2016/17, 4.10 | WBT: realimentacion a partir de latencias para moderar writeback [8]. | Carril separado de TUBO fuerte. No confundir objetivo de 2 ms con latencia garantizada. |
| 2017, 4.11/4.12 | mq-deadline, Kyber y BFQ para almacenamiento moderno [9,10,11]. | Tres decisiones independientes: orden temporal, objetivo latencia, justicia interactividad; medir CPU y throughput. |
| 2018, 4.20 | PSI hace visibles esperas por recursos, global y cgroup [12]. | Radar de TUBO; medir intervalos, no solo MB/s. |
| 2019, 5.1/5.4 | io_uring y EROFS [13,14]. | io_uring solo aporta si apps lo usan; preservar EROFS inmutable para sistema, ext4 para juego. |
| 2022, 6.1 | Multi-Gen LRU, politica alternativa para decidir que conservar o recuperar [15]. | Comparar refaults y reclaim antes de reservar RAM. No forzar activacion si no se dispone. |
| 2023-2026 | ZRAM y control de memoria compresion [16]; EROFS evoluciona con mas algoritmos y file-backed mounts [17]. | ZRAM acotado para anonima fria; no writeback al SSD. Mantener EROFS actual y medir compresion aparte. |
| Dic 2026 | Kernel.org lista 7.4 (20 dic) y estable 7.3.11 (23 dic) [18]. Correcciones recientes iomap/io_uring incluyen esperas de E/S y contabilidad [19]. | La version instalada es 7.3.0-rc7. Auditar cambios de estable y construir por separado; ninguna correccion garantiza mejores FPS SATA. |

## Auditoria del kernel exacto instalado

A:/EFI/ULTRA/ULTRA-PC.EFI coincide con SHA256
11a498d929c181a1843125d1e4511052e59eba68b1852eb5d04021c1e2657a12.
QEMU aislado sobre copia: uname 7.3.0-rc7-pc-g32c52ec87d62.
- Existe io_uring_disabled=0; no prueba uso por juegos.
- Existen planificadores none, mq-deadline y kyber; BFQ no se expone en vda.
- Controladores cgroup cpuset, cpu, io, memory, hugetlb, pids, rdma, misc.
- WBT, MGLRU, ZSWAP y control ZRAM no expuestos en ese entorno. No afirmar
  ausencia de compilacion cuando /proc/config.gz no existe. SATA puede
  exponer propiedades diferentes de VirtIO.
- No existe swap activo en QEMU; informe metal confirmaba cero swap.
  La receta actual ya solicita ZRAM y SWAP, no son prueba de despliegue.
- /juegos en metal: Kingston A400, SSD SATA 480 GB; E/S some avg10 max 84.4%,
  1.383 s media acumulada de escritura (no NAND individual), 1.955.170
  eventos memory.max sin OOM. La prioridad es separar E/S y reclaim.
- Evidencia: evidencias/ssd-capacidades-20261228/report.txt.

## Siguiente programa de ensayos (orden y criterios)

P0: conservar TUBO 0.3 validado, medir metal base, fuerte, WBT si esta
disponible. Presion, cola, bytes, refaults, p95/p99 frametime, tiempo partida.
P1: candidato de kernel separado con IKCONFIG/PROC, WBT disponible pero sin
cambiar default, MGLRU disponible pero desactivado por defecto, BFQ modular,
ZRAM/LZ4 sin writeback. Fragmento config/ssd-laboratorio.config, NO fusionado,
NO compilado. Los simbolos se comprobaron en Kconfig del commit exacto.
Verificar olddefconfig y dependencias antes de compilar. Identidad ABI y
driver NVIDIA se mantienen separados; no sustituir EFI activo.
P2: cgroup I/O. Solo habilitar/delegar controller y aislar trabajos que se
pueden identificar inequivocamente; no confundir instalacion Steam con juego.
Comparar io.stat y throttling de fondo, no imponer limite a todo el usuario.
P3: cooperacion RAM/SSD: hasta 1 GiB de presupuesto de solicitud de prefetch
para rangos efectivamente usados, memoria recuperable y abortar al aparecer
presion. Cache caliente/fria medida con mismos archivos, incluir costo
de precarga; nunca limpiar cache global ni fijar 1 GiB. Evaluar MGLRU antes.
P4: ZRAM solo anonima fria, limite fisico de memoria, LZ4 y no backing SSD,
medir ratio, CPU y eventos memory.max; no reemplaza page cache.
P5: comparacion filesystem F2FS/ext4/EROFS en imagen sintetica, preservar
journal, medir misma carga y no migrar disco real sin beneficio probado.
P6: actualizar kernel 7.3 estable o 7.4 en rama independiente; examinar
changelogs y reconstruir NVIDIA/UEFI, verificaciones de boot, driver e I/O.
No confundir actualidad con rendimiento universal; medir primero.

## Referencias

1. Rik van Riel, Linux 2.4 VM, USENIX 2001: https://www.usenix.org/legacy/publications/library/proceedings/usenix01/freenix01/full_papers/riel/riel_html/index.html
2. Linux 2.4 internals: https://kernel.org/doc/mirror/lki-single.html
3. Ext4 high-level design: https://docs.kernel.org/6.16/filesystems/ext4/overview.html
4. Ext4 journal: https://docs.kernel.org/admin-guide/ext4.html
5. Linux man pages fadvise: https://man7.org/linux/man-pages/man2/posix_fadvise.2.html
6. Jens Axboe 3.13 block pull: https://lkml.iu.edu/1311.1/00328.html
7. F2FS design FAST15: https://www.usenix.org/conference/fast15/technical-sessions/presentation/lee
8. Jens Axboe 4.10 block pull: https://lkml.rescloud.iu.edu/1612.1/01878.html
9. mq-deadline Jan 2017: https://lkml.iu.edu/1701.1/03298.html
10. Kyber: https://docs.kernel.org/block/kyber-iosched.html
11. BFQ: https://docs.kernel.org/block/bfq-iosched.html
12. PSI: https://docs.kernel.org/accounting/psi.html ; historial 2018: https://lkml.iu.edu/1808.3/02679.html
13. io_uring 5.1 pull: https://lkml.iu.edu/1904.2/07131.html
14. EROFS: https://erofs.docs.kernel.org/en/latest/
15. MGLRU 6.1: https://docs.kernel.org/6.1/mm/multigen_lru.html
16. ZRAM: https://docs.kernel.org/7.3/admin-guide/blockdev/zram.html
17. EROFS features: https://erofs.docs.kernel.org/en/latest/features.html
18. Linux releases: https://www.kernel.org/
19. Stable changelog: https://www.kernel.org/pub/linux/kernel/v7.x/ChangeLog-7.3.11

Kconfig del commit exacto:
- https://raw.githubusercontent.com/torvalds/linux/32c52ec87d6245ee2d12ed5dd509e40062939b50/block/Kconfig
- https://raw.githubusercontent.com/torvalds/linux/32c52ec87d6245ee2d12ed5dd509e40062939b50/block/Kconfig.iosched
- https://raw.githubusercontent.com/torvalds/linux/32c52ec87d6245ee2d12ed5dd509e40062939b50/mm/Kconfig
- https://raw.githubusercontent.com/torvalds/linux/32c52ec87d6245ee2d12ed5dd509e40062939b50/init/Kconfig
- https://raw.githubusercontent.com/torvalds/linux/32c52ec87d6245ee2d12ed5dd509e40062939b50/drivers/block/zram/Kconfig
