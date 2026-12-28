# TUBO 0.4: cooperacion RAM/SSD y observacion (28 dic 2026)

1. Precarga opt-in: `ultra io cache MiB offset_bytes ruta_relativa`.
   Ejemplo de sintaxis (no es archivo detectado):
   `ultra io cache 512 0 'Steam/steamapps/common/Juego/archivo.pak'`.
   Maximo 1024 MiB de consejos de lectura por ensayo, lotes 8 MiB espaciados
   100 ms, plazo 60 s, un ensayo cooperativo por inode de /juegos. No se
   reserva RAM fisica, no se duplica archivo ni se hace mlock, no se escribe
   a /juegos. FADV_WILLNEED es asesoramiento al kernel, no residencia
   garantizada; por eso resident_bytes=null y advised_bytes no es cache real.
   Se exige usuario no-root y cgroup ultra-usuario, identidad de /juegos
   ext4 SATA verificada, archivo regular con ruta relativa y sin enlaces
   simbolicos ni cruces de dispositivo. Se detiene ante mutacion del archivo,
   MemAvailable bajo 2 GiB+un lote, margen de cgroup bajo 1 GiB+un lote,
   avance de memory.events max, PSI IO>=10%, CPU>=20%, memoria sesion>=2%,
   o ausencia de contadores. No se precarga un juego entero sin evidencia.
2. Contabilidad de IO: al preparar la sesion habilitar +io si el kernel lo
   ofrece y observar io.stat agregado y, si se puede, por hijo. Si no se
   ofrece o la delegacion falla, no interrumpir el escritorio. No se escriben
   io.max ni io.weight ni se modifica el techo de memoria. WBT/Kyber/TUBO
   anteriores permanecen opt-in y se restauran.
3. Kconfig: fragmento SSD y gate posterior a olddefconfig, exige
   dependencias, BFQ modular, MGLRU disponible sin autoactivarse, WBT sin
   activacion automatica, ZRAM sin writeback a SSD. Script
   preparar_ssd_kernel_lab.sh requiere fuente exacta sin modificaciones,
   configuracion base y salida nueva; solo resuelve config. No hay taller
   conectado ni fuente del kernel en el checkout Windows, por tanto no se
   compilo ni desplazo el kernel instalado.

## Pruebas

QEMU Linux: 38/38 de politica y cache, 10/10 de latencia; FADV_WILLNEED
real en archivo temporal del invitado, no medicion de SSD fisico; guardas
de raiz, symlink, rango, presion y mutacion parcial comprobadas por fixtures.
QEMU separado: LIMITES-IO-OBSERVACION-OK, io.stat de sesion y por hijo,
io.max sin cuotas si existe; regresiones de limite, pidfd, CPU, OOM nativo,
latencia 98 intervalos y otros controles pasaron. OOM de prueba sintetica
64 MiB, no se mata proceso del usuario fuera del invitado.
Gate Kconfig: 6/6 fixtures, no constituye resolucion real olddefconfig.
Fuentes: docs/SSD-CRONOLOGIA-LINUX.md y
https://man7.org/linux/man-pages/man2/posix_fadvise.2.html ;
https://docs.kernel.org/admin-guide/cgroup-v2.html .

Siguiente evidencia al metal: ejecutar radar durante misma carga, identificar
archivos/rangos frecuentes (no enumerar archivos indiscriminadamente),
comparar tiempo de carga que incluye precarga, contadores disk/cgroup,
refaults y frametime. Si empeora, desactivar candidato de cache.

## Candidata de arranque

2960871424 bytes (+4096 respecto a la imagen instalada). SHA256
aa0363263001c7370c1fbab8e51880da7bebfd6632f358e85e1bdd2c14cf1612.
168914 entradas intactas; solo dos archivos de politica cambiaron.
Arranque QEMU independiente: contabilidad IO activa, 3 muestras de radar,
precarga como root rechazada, disco virtual rechazado. Preflight con respaldo
C y protegidos aprobado; no se instala en A:.
Prueba adicional Windows: 39 tests (3 omitidos por plataforma) incluye
mutacion de archivo y cancelacion por plazo. QEMU 38+10 y axiomas OOM previos.
