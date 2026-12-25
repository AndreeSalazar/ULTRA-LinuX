# Auditoría RAM / auxiliares nativos — 25-12-2026

## Método
WHPX, 2 CPU virtuales, 4 GiB, software, disco GPT sintético de laboratorio
con snapshot; sin discos físicos. SHA EROFS base
`fdd6ff023c471e8860b7c5632c2561582347d04676a22aae7dfa703cce74e0dd`
verificado en el host antes de cada arranque frío; no se calienta su caché
con sha256sum del dispositivo en el huésped. Esperar 15s y 45s tras Waybar.
Medir MemTotal - MemAvailable y PSS de cada proceso (RSS no se suma como RAM
exclusiva). CPU es delta de ticks de un núcleo lógico, no del total de CPU.
El contador wchar mide bytes lógicos escritos, no E/S física.

## Resultados reproducibles
| Indicador a 45s | Base fría | Cuatro auxiliares |
|---|---:|---:|
| RAM usada estimada (MiB) | 360,97 | 338,03 |
| PSS total de procesos (MiB) | 433,79 | 406,37 |
| USB (root + usuario), PSS | 19,75 | 11,08 |
| Portapapeles supervisor, PSS | 9,32 | 0,38 |
| Espacio, PSS | 6,56 | 0,42 |
| Medidor de sesión, PSS | 0,85 | 0,52 |
| Medidor de sesión, CPU % de un hilo | 4,08 | 0,16 |

Primera ejecución optimizada con archivos de pruebas ya en tmpfs: 365,88 MiB
usados, 411,55 MiB PSS. No es una comparación válida de RAM global;
se repitió sin material de prueba hasta después de la muestra, obteniendo
338,03 MiB (22,94 MiB menos, ~6,4%). La variación entre arranques existe.
El 96% menos CPU del medidor se refiere a ese proceso en este intervalo;
no significa 96% menos CPU del sistema, ni acredita más FPS en hardware.

Logs de laboratorio: `build/auditoria-ram-normal-frio-20261225-132644/audit.json`,
`build/auditoria-ram-optimizado-frio-20261225-133416/audit.json`.
Primera corrida con material de prueba en tmpfs:
`build/auditoria-ram-optimizado-frio-20261225-133245/audit.json`.
Se queda intacto XWayland y el ayudante REDlauncher. Suprimir temporalmente
ese ayudante no elimina XWayland; éste permanece ~63 MiB PSS y el cliente
X11 de prueba abre correctamente. Tampoco se cambian OOM ni los discos.

## Diseño seleccionado
- Medidor de sesión: Rust std, lee procfs sin bucles de Bash; esquema v1,
  permisos, límite de 120 muestras / 128 procesos, consultas con UID1000 y
  timeout conservados. Fuente de referencia: https://github.com/eminence/procfs.
- USB: inotify del kernel, observador nativo solo de usuario. Supervisor root
  y montaje/expulsión intactos. Estado inicial, reemplazos atómicos,
  reconciliación y fallback. Referencias: https://github.com/hannobraun/inotify-rs
  y https://github.com/Smithay/udev-rs (no se sustituye la capa root).
- Portapapeles: Rust para supervisar wl-paste; mantiene almacenamiento, cuotas,
  pines, pausa, privacidad y permisos. Se conserva wl-clipboard en C;
  https://github.com/YaLTeR/wl-clipboard-rs es una referencia, no dependencia.
- Espacio: Rust, GNU df por episodio y aviso limitado; panel Python solo bajo
  demanda. Se conserva GNU coreutils, no se sustituye todo por uutils.
- Compositor y barra: Hyprland ~180 MiB PSS (95 anónimo); XWayland ~60
  (22,45 anónimo) y Waybar ~32 (9,15 anónimo). El resto está compartido
  o respaldado por archivos. SFWBar (C/GTK3, https://github.com/LBCrion/sfwbar)
  es candidato para A/B; Ironbar (Rust/GTK4, https://github.com/JakeStanger/ironbar)
  no tiene ahorro verificado, y yambar (C/pixman) no conserva iconos reales
  del dock sin trabajo extra. Labwc (C/wlroots,
  https://github.com/labwc/labwc) puede iniciar XWayland bajo demanda; requiere
  un perfil experimental separado por las integraciones Hyprland. Niri
  (Rust/Smithay, https://github.com/niri-wm/niri) recurre a xwayland-satellite.
  No se cambia Grafito ni compatibilidad de NVIDIA/Wine sin medir.
  Criterio de barra: ahorro mediano >=10 MiB PSS total y sin perder
  nueve escritorios, títulos, HUD, volumen, iconos reales ni atajos.

## Pruebas
12 pruebas nativas Linux (medidor 4, USB 3, espacio 5), 14 pruebas Python USB,
4 de espacio, 3 de vida del supervisor portapapeles (33 en total).
Prueba real de texto y PNG por Wayland, pines, pausa y modo 0600 aprobada;
medidor `--once`, modo inválido y rechazo de ejecución sin privilegios
aprobados. Consulta real de espacio disponible aprobada. No prueba juegos
ni conexiones USB físicas.

`scripts/auditar_ram_reposo_qemu.py` admite la base GPT sintética, SHA,
variantes normal/sin-puntero/optimizado y tar local de pruebas; los archivos
en tmp/ solo se extraen después de medir. Los instaladores Rust se integran
en ambos constructores. La instalación física se decide después de la
validación de imagen. No se cambia A: ni se hace push para esta auditoría.
## Evidencia posterior: Windows, durante el despliegue
Imagen final EROFS 2920947712 bytes, SHA256
`b3234657b27bf04949631790b249601d3530841495bda33f9041c5238393dcd1`.
fsck y export verificados. Arranque independiente:
`build/archivos-qemu-20261225-134026/serial.log` (hashes de binarios,
terminal, portapapeles, explorador, centro, Super+número y rescate Cage).
Instalación autorizada en A: 13:46 Lima; 22 archivos activos respaldados por
SHA256 en C y tres respaldos previos conservados en A, más copia anterior
activa adicional en A. EFI y datos íntegros, volumen Healthy. Recibo privado
local `build/archivos-qemu-20261225-133539/instalacion.json`.

Eddi informó un tirón de Windows mientras se construía QEMU. La captura
después de recuperarse fue normal (CPU global 3–7%, RAM disponible 8267–8405
MiB, cola de disco 0). La siguiente captura de 30 muestras, 13:44:27–13:45:34,
durante la copia autorizada a A, registró 7666–8116 MiB disponibles y colas
máximas A=1, C=0, D=0. Se calculó PERF_AVERAGE_TIMER con diferencias de
numerador y base, dividido por Frequency_PerfTime; ver
https://learn.microsoft.com/en-us/windows/win32/wmisdk/timer-algorithm-counter-types
y https://learn.microsoft.com/en-us/windows/win32/perfctrs/calculating-counter-values.

| Disco Windows | Lectura media | Escritura media | Escrituras | Escritura MiB/s |
|---|---:|---:|---:|---:|
| Disk 0, A:, Kingston SA400S37480G SATA | NA | 95,31 ms | 702 | 10,45 |
| Disk 2, C:, Kingston SNV2S1000G NVMe | 0,33 ms | 0,22 ms | 1677 | 7,80 |
| Disk 1, D:, Kingston SA400S37120GB SATA | NA | NA | 0 | 0 |

El intervalo de escritura media máximo de A fue 102,41 ms (22
operaciones), no latencia máxima individual. El Disk 0 de 480 GB tiene
partición EFI de 600 MiB, A de 32 GiB y partición Linux de 414,5 GiB: encaja
con sda3 /juegos del arranque físico. Raw local `build/auditoria-windows-20261225-1344.jsonl`.
No hay correlación temporal con un tirón reportado dentro de esta captura:
es evidencia de latencia alta de E/S en el mismo disco durante copia,
no diagnóstico definitivo de daño físico, controlador ni kernel.
Próxima comprobación al metal: `ultra latencia guardar` justo durante
Brave+juego y anotar segundo del tirón; correlacionar PSI de E/S, disco,
memoria y CPU. No deshabilitar OOM ni modificar el SSD a ciegas.