# ULTRA-LinuX | Matriz integral de cumplimiento
**Eddi Andreé Salazar Matos · 26-12-2026 · 08:20 Lima**

## Cómo usar este documento

La auditoría comprende **la totalidad del inventario de paquetes capturado (582), los 646 archivos de código/configuración/scripts de los directorios examinados y 78 contratos técnicos de ULTRA**. No equivale a auditar cada línea del kernel upstream ni cada biblioteca de terceros. SUPER GRAFO indexó 3 028 archivos de la carpeta, leyó 359 fuentes y consultó las 646 rutas una por una; no se recortó. El inventario ampliado consultó 3 036 rutas del repositorio, todas con detalle de SUPER GRAFO: 646 componentes y 2 390 archivos documentales, evidencias, metadatos u otros recursos. Se excluyó un archivo privado de configuración y los nuevos productos de esta propia auditoría. Indexar una ruta no significa ejecutar sus pruebas. El mapa es léxico, no un análisis formal de seguridad ni del código en ejecución.

| Archivo | Filas | Para qué sirve |
|---|---:|---|
| [PAQUETES.tsv](PAQUETES.tsv) | 582 | Versión, familia, descripción del registro, arquitectura, razón, procedencia, dependencias, consumidores, cumplimiento y mejora |
| [DEPENDENCIAS.tsv](DEPENDENCIAS.tsv) | 2 852 | Cada requisito y sus candidatos por nombre/proveedor; no finge resolver ABI |
| [RECETA-FALTANTES.tsv](RECETA-FALTANTES.tsv) | 10 | Solicitudes cuyo nombre no figura en el inventario |
| [COMPONENTES.tsv](COMPONENTES.tsv) | 646 | Cada ruta consultada por SUPER GRAFO, señales, vecinos, categoría, evidencia y acción |
| [CONTRATOS.tsv](CONTRATOS.tsv) | 78 | Función, estado, prioridad, evidencia y criterio verificable de cierre |
| [INVENTARIO-REPOSITORIO.tsv](INVENTARIO-REPOSITORIO.tsv) | 3 036 | Todas las rutas públicas del alcance local, clasificación y señales de SUPER GRAFO |
| [RESUMEN.json](RESUMEN.json) | — | Totales conciliados y hashes de imágenes |

**Estados:** Cumple = evidencia dentro del alcance indicado (metadata, QEMU, histórico, preparación, diseño o laboratorio); NO significa certificado en producción. Parcial = un aspecto existe pero falta otro, o solo hay evidencia del subsistema. PENDIENTE = sin prueba individual suficiente. NO_CUMPLE/NO_IMPLEMENTADO = brecha concreta. REVISION_HEURISTICA = una señal que exige verificar invariantes, no una vulnerabilidad demostrada. RESCATE = conservar alternativa hasta equivalencia. NO_EJECUTABLE/LABORATORIO/HERRAMIENTA_TALLER = recurso o código no acreditado como proceso residente.

**Prioridad:** P0 bloqueo de arranque, seguridad de datos, compatibilidad y uso diario; P1 estabilidad, regresión y migración; P2 mejoras opcionales o mantenimiento. Nunca desinstalar por una alerta o por ausencia de una relación léxica.

## Resultado de los contratos

| Resultado | Cantidad |
|---|---:|

| Cumple en alcance indicado | 34 |
| Parcial o evidencia indirecta | 28 |
| Pendiente / revisar | 10 |
| No cumple / no implementado | 6 |

### Brechas explícitas (hay que cerrarlas antes de declarar equivalencia completa)

| ID | Categoría | No cumple / no implementado | Prioridad |
|---|---|---|---|
| ARR-07 | Arranque | Selector firmado que actualice E sin repack | P0 |
| GPU-11 | Gráficos | Fondos animados MP4/WebM y pausa oculta | P2 |
| WAY-05 | Wayland y ventanas | xdg_popup y menús emergentes | P0 |
| X11-03 | X11 y gaming | DRI3/GLAMOR acelerado | P0 |
| PKG-04 | Independencia Arch | Proveniencia no Arch del sistema diario | P1 |
| PKG-08 | Independencia Arch | Bootstrap completo sin pacman/repositorios Arch | P1 |

## Paquetes: inventario actual verificado

Los 582 registros tienen candidato por nombre para todas sus dependencias declaradas: 2 852 requisitos, cero nombres sin candidato. Los 582 registros identifican un packager del dominio Arch Linux. Esto prueba el origen de los metadatos del proveedor, no que cada paquete funcione en todas las situaciones. Ningún paquete se puede considerar independiente de Arch solo por ser una biblioteca upstream. 88 motivos de instalación no especificados; 494 marcados como dependencias. El estado funcional se reserva para las pruebas disponibles, y no se inventa una prueba individual para 564 paquetes.

| Familia | Paquetes | Solicitudes directas presentes | Candidatos por nombre | Prioridad de trabajo |
|---|---:|---:|---:|---|
| Multilib 32 bits | 92 | 6 | 92 | Conservar; verificar ABI 32-bit, SONAME y juego real; no inferir proveedor por nombre. |
| Base y ABI | 61 | 14 | 61 | Conservar; reconstruir upstream en staging y verificar ABI/boot. |
| Interfaz y fuentes | 60 | 11 | 60 | Conservar; probar aplicaciones, textos, selector, escalado y tema. |
| Desarrollo y matemáticas | 54 | 7 | 54 | Separar taller de runtime cuando el grafo de uso lo permita; verificar consumidores. |
| Audio y multimedia | 49 | 8 | 49 | Conservar; validar audio/decodificación real, latencia y consumo. |
| X11 y compatibilidad | 45 | 4 | 45 | Conservar; medir clientes X11, entrada, DRI3/GLAMOR y limpieza. |
| Red y conectividad | 39 | 5 | 39 | Conservar; verificar cliente real, DNS/TLS, reconexión y medición de red. |
| Compresión y formatos | 37 | 0 | 37 | Conservar; piloto upstream por familia, hashes, consumidores, formatos y rollback. |
| GPU y gráficos | 36 | 4 | 36 | Conservar; comprobar interoperabilidad, sincronización, resolución y recuperación en metal. |
| Seguridad e identidad | 35 | 6 | 35 | Conservar; revisar configuración, permisos y procedencia, probar autenticación y aislamiento. |
| Escritorio y rescate | 26 | 15 | 26 | Conservar rescate; clasificar llamadas de sesión y medir equivalencia antes de retirar. |
| Discos y dispositivos | 23 | 3 | 23 | Conservar; verificar dispositivo real, recuperación y operaciones no destructivas. |
| IPC y bibliotecas comunes | 14 | 1 | 14 | Conservar; verificar consumidores y ABI antes de cambiar proveedor. |
| Aplicaciones y utilidades | 6 | 3 | 6 | Comprobar si se usa en sesión diaria o rescate; medir antes de retirar. |
| Juegos y compatibilidad Win | 5 | 3 | 5 | Conservar; verificar Steam/Proton/ABI, GPU y juegos reales. |

* Único paquete fuera de las raíces fijas por candidatos: awww, motor opcional que la receta añade en otra etapa. No es un huérfano demostrado ni una orden de retirarlo.
* 92 paquetes multilib: conservar hasta verificar el ABI, Steam, DXVK/VKD3D y juegos.
* Los diez faltantes por nombre merecen investigar paquete sustituto, binario instalado o receta obsoleta; no instalar ni quitar a ciegas.

## Código propio: categorías completas

| Categoría | Archivos | Señales seguridad | Señales elegancia |
|---|---:|---:|---:|
| Pruebas y verificación | 125 | 0 | 0 |
| Construcción y empaquetado | 99 | 0 | 0 |
| Guardianes laboratorio | 90 | 0 | 4 |
| Configuración / activos | 84 | 0 | 0 |
| Grafito Wayland/X11 | 23 | 0 | 10 |
| Grafito geometría / shell | 23 | 0 | 21 |
| Grafito KMS / Vulkan | 22 | 10 | 96 |
| Juegos y aplicaciones | 20 | 0 | 0 |
| ULTRA PKG | 20 | 0 | 0 |
| Laboratorio gráfico | 19 | 0 | 18 |
| Herramientas Rust Ring 3 | 16 | 0 | 10 |
| Arranque C y EFI | 14 | 0 | 4 |
| Guardianes producción | 13 | 0 | 0 |
| Interfaz y ergonomía | 13 | 0 | 0 |
| Recursos y diagnóstico | 13 | 0 | 0 |
| Almacenamiento y archivos | 12 | 0 | 0 |
| Arranque y sesiones | 11 | 0 | 0 |
| Caja y aislamiento | 10 | 0 | 0 |
| Seguridad y actualizaciones | 6 | 0 | 0 |
| GPU y pantalla | 5 | 0 | 0 |
| Red y hora | 5 | 0 | 0 |
| Audio | 2 | 0 | 0 |
| Artefacto o documentación | 1 | 0 | 0 |

Las 10 señales de Seguridad no son fallos demostrados; se concentran en FFI/Vulkan. Las 163 de Elegancia apuntan a mantenibilidad; revisar los contratos, no eliminar automáticamente bloques unsafe. El análisis marca 359 fuentes leídas y 157 relaciones léxicas; no conoce todas las relaciones en Bash, manifiestos, FFI y ejecución. Eso explica por qué hay que verificar el perfil instalado.

## Lista de TODOS los contratos por categoría
Cada fila tiene identificador estable. El archivo CONTRATOS.tsv conserva la referencia de evidencia individual; aquí se muestran estado y criterio de cierre.

### Arranque

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| ARR-01 | UEFI directo sin GRUB | CUMPLE_HISTORICO | P1 | Arrancar PC y perfil genérico sin cargador alternativo. |
| ARR-02 | PID 1 propio en C y consola BusyBox | CUMPLE_QEMU | P0 | Arranque frío, PID 1 correcto, consola recuperable y apagado limpio. |
| ARR-03 | Menú E abre la misma versión que daily | CUMPLE_QEMU | P0 | Prueba E una vez por release; hash idéntico del ELF y versión física. |
| ARR-04 | Aislamiento de imagen inmutable y datos | CUMPLE_VERIFICACION | P0 | Validar 168870 entradas y preservar EFI/datos/daily. |
| ARR-05 | Rescate Hyprland NVIDIA, automático y Cage | CUMPLE_RUTAS_QEMU | P0 | Arranque físico de rescate y retorno a consola. |
| ARR-06 | Perfil hardware auto verificado | PARCIAL | P1 | Probar perfiles PC y genérico en hardware distinto sin adivinar configuración. |
| ARR-07 | Selector firmado que actualice E sin repack | NO_IMPLEMENTADO | P0 | Elección validada, firma/pin, falla cerrada hacia rescate; no scripts FAT arbitrarios. |
| ARR-08 | Respaldo anterior activable | CUMPLE_VERIFICACION | P0 | Simular restauración en copia; validar retorno físico antes de eliminar backups. |

### Seguridad

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| SEG-01 | Raíz privada pivot_root y navegador sandbox | CUMPLE_QEMU_HISTORICO | P0 | Verificar NoNewPrivs, seccomp, user namespace y UID real en 0.49. |
| SEG-02 | Menú privilegiado separado de apps de usuario | PARCIAL | P0 | Comprobar que /bmo y raíces privilegiadas no se exponen a clientes. |
| SEG-03 | Canal de versiones firmado Ed25519 y SHA256 | CUMPLE_PREPARACION | P1 | Rechazar firma inválida, hash incorrecto y versión manipulada. |
| SEG-04 | Activación A/B recuperable tras apagón | PARCIAL | P0 | Prueba real de interrupción, sin escribir raíz activa incompleta; rollback comprobado. |
| SEG-05 | Guardianes C17 GCC/LLVM y cobertura UB | PARCIAL | P1 | Repetir evidencia para fuentes actuales, distinguir minas y producción. |
| SEG-06 | Invariantes de sigaction, tm e input_event | REVISION_HEURISTICA | P0 | Revisar tipo C, validez zeroed, inicialización y retornos. |
| SEG-07 | Invariantes de un slice de captura GPU | REVISION_HEURISTICA | P0 | Demostrar puntero, tamaño, inicialización, fence y vida útil; tests límite. |
| SEG-08 | Concentración de lógica Vulkan/FFI | PARCIAL | P0 | Dividir recursos, presentación y composición conservando pruebas. |
| SEG-09 | Certificación completa del sistema | PENDIENTE | P1 | Ejecutar revisión Linux y ampliar cobertura; cero señales no significa cero vulnerabilidades. |

### Gráficos

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| GPU-01 | Vulkan DRM/KMS directo RTX 3060 sin Hyprland | CUMPLE_METAL_HISTORICO | P0 | Repetir 0.49 en monitor, validar presentación y retorno. |
| GPU-02 | Seat y KMS atomic test-only | CUMPLE_QEMU | P0 | Repetir selección GPU, permisos y recuperación física. |
| GPU-03 | Liberación KMS en retorno normal e interrumpido | CUMPLE_QEMU | P0 | Consola restaurada, seat liberado; interrupción física. |
| GPU-04 | 1920×1080 y 75 Hz lógicos en cliente | CUMPLE_QEMU | P0 | Confirmar 74.97 Hz nativos, p95 de frametime, diferentes monitores. |
| GPU-05 | DMA-BUF y cero lectura CPU en presentación | CUMPLE_METAL_HISTORICO | P0 | Prueba 0.49 con clientes acelerados e importación efectiva. |
| GPU-06 | Buffer y caché de cursores sin regenerar escena | CUMPLE_QEMU | P1 | Medir movimiento sostenido y latencia de entrada en metal. |
| GPU-07 | Precisión global de texto y escalado HiDPI | PARCIAL | P1 | Comparar píxeles nativos en 1080p, 1440p y escala fraccional. |
| GPU-08 | Multi-monitor, HDR y escalado por salida | PENDIENTE | P2 | Probar hotplug, modos por monitor y recuperación sin alterar sesión. |
| GPU-09 | Fondo estático Vulkan detrás de clientes, carga única | CUMPLE_QEMU | P1 | Medir VRAM y CPU idle física; conservar una sola textura. |
| GPU-10 | Importar PNG/JPEG y encuadrar | PARCIAL | P1 | Probar selector interactivo, formatos, transparencia, tamaño límite. |
| GPU-11 | Fondos animados MP4/WebM y pausa oculta | NO_IMPLEMENTADO | P2 | Decodificación acotada, pausar cuando escritorio cubierto, cero proceso innecesario al jugar. |
| GPU-12 | Comparativa de consumo físico respecto a Hyprland | PENDIENTE | P0 | Mismo equipo, carga, Hz y tiempo; PSS RAM, VRAM, CPU y p95 FPS. |

### Wayland y ventanas

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| WAY-01 | Cliente GTK real y entrada | CUMPLE_QEMU | P0 | Brave/GTK nativos, entrada y foco en METAL. |
| WAY-02 | Resize, mover y cerrar ventana | CUMPLE_QEMU | P0 | Aplicaciones distintas y arrastre con ratón; verificar geometría. |
| WAY-03 | Tres botones y maximizar/minimizar/restaurar | CUMPLE_QEMU | P0 | Chrome no tapa apps; maximizar y restaurar geometría exacta. |
| WAY-04 | Diálogo modal sobre pantalla completa | CUMPLE_QEMU | P0 | Validar selector real, foco padre y regreso. |
| WAY-05 | xdg_popup y menús emergentes | NO_CUMPLE | P0 | Configurar posición, grab, eventos, reposición y cierre sin descartar popup. |
| WAY-06 | Subsurfaces, orden y clipping | PARCIAL | P0 | Fixture real con árbol y daño de subsurface, z-order y eventos. |
| WAY-07 | Portales de archivos/captura de pantalla | PARCIAL | P0 | Portal GTK, selector de archivos real y captura de aplicación. |
| WAY-08 | Dock de tarea real y estado de ventana | CUMPLE_QEMU | P1 | Activar/restaurar apps físicas sin duplicar. |
| WAY-09 | Registro de apps e iconos dinámicos | PARCIAL | P1 | Leer .desktop, app_id y WM_CLASS; apps no conocidas también aparecen. |
| WAY-10 | Configuración singleton y foco | CUMPLE_QEMU | P1 | Guardar resolución, tema, ratón y fondo; aplicar y recuperar perfil real. |
| WAY-11 | Texto Unicode y emoji | CUMPLE_QEMU | P1 | Probar caracteres, emoji compuesto, app GTK y navegador. |
| WAY-12 | Portapapeles texto sintético | CUMPLE_QEMU_LIMITADO | P0 | Prueba copiar/pegar entre aplicaciones reales. |
| WAY-13 | Portapapeles archivos y arrastrar/soltar | PARCIAL | P0 | Probar MIME uri-list, copia/movimiento y drag-and-drop. |
| WAY-14 | Captura Super+S e imágenes | PARCIAL | P1 | Captura física 0.49, resolución y liberación sin lectura continua. |
| WAY-15 | Vista general con preview de ventanas reales | PARCIAL | P1 | Vista general de apps Wayland/X11 con miniaturas seguras y navegación. |

### X11 y gaming

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| X11-01 | XWayland rootless solo bajo demanda | CUMPLE_QEMU_SOFTWARE | P0 | Arrancar Steam y Xlib real en metal; cerrar sesión y servidor. |
| X11-02 | Cookie privada, sin TCP y limpieza reinicio | CUMPLE_QEMU | P0 | Repetir cookie incorrecta, socket, lock, procesos y dos sesiones. |
| X11-03 | DRI3/GLAMOR acelerado | NO_CUMPLE | P0 | Ruta física NVIDIA/AMD, buffers DMA y Steam acelerado; mantener fallback. |
| X11-04 | Steam GUI en Grafito | PARCIAL | P0 | Arranque, sesión, biblioteca, juego y cierre; error antiguo XOpenDisplay superado con cliente real. |
| X11-05 | Gaming multilib 32/64 y ABI NVIDIA | PENDIENTE | P0 | Steam, Proton, DXVK/VKD3D, versiones emparejadas y compatibilidad real. |
| X11-06 | Heronite/GOG/Epic y juegos concretos | PARCIAL | P0 | Prueba real por título con logs, FPS, pausa y cambio de ventana. |
| X11-07 | Medición objetiva de FPS y latencia de juego | PENDIENTE | P1 | Mismos ajustes y escena, p95/p99, GPU y CPU, no inferir por FPS virtual. |

### Servicios y recursos

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| SYS-01 | PipeWire y audio maestro | CUMPLE_METAL_HISTORICO | P1 | Salida física 0.49, mute, guardado de volumen y latencia. |
| SYS-02 | Audio 1 ms sin cortes | PENDIENTE | P1 | Medir xruns y latencia real bajo carga, no prometer meta. |
| SYS-03 | Monitor USB y auxiliares Rust | CUMPLE_QEMU_HISTORICO | P1 | Inserción/retiro, permisos y latencia de notificación real. |
| SYS-04 | Recuperar memoria sin matar juegos de forma arbitraria | PARCIAL | P0 | Memory.high, OOM nativo, reservas, juego+Brave y condiciones reales. |
| SYS-05 | Diagnóstico RSS, PSS, RAM y CPU | EVIDENCIA_SUBSISTEMA | P1 | Separar RSS compartido, PSS e I/O; comparar mismo escenario. |
| SYS-06 | zram y gestión de inactividad | PENDIENTE | P2 | Kernel con soporte y A/B frente a swap/compresión, sin activar a ciegas. |
| SYS-07 | Latencia de disco y almacenamiento | PARCIAL | P1 | Medir I/O PSI, fsync y p95 con juego; revisar SSD sin cambios destructivos. |
| SYS-08 | Red Realtek enlace y estabilidad | CUMPLE_METAL_HISTORICO | P1 | Medir 100 Mbps real, negociación y router; no exigir 1Gbps sin hardware. |
| SYS-09 | Hora y zona local persistentes | PARCIAL | P2 | Verificar RTC, zona y NTP sin depender de cron de otra sesión. |

### Archivos y recuperación

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| FILE-01 | ULTRA Archivos motor Rust y paginación | EVIDENCIA_SUBSISTEMA | P1 | Pruebas de listado/copia/move con nombres especiales y errores reales. |
| FILE-02 | Archivos, papelera y no sobrescritura | PARCIAL | P0 | Mantener datos, comprobar destino existente, links y restauración. |
| FILE-03 | Chequeo ext4 de juegos sin escritura primero | CUMPLE_DISEÑO | P0 | No reparar sin palabra exacta y respaldo; ensayo en imagen desechable. |
| FILE-04 | Discos Windows separados y acceso seguro | PARCIAL | P0 | Verificar permisos, mounts, NTFS/ext4 y recuperación con copia. |

### Independencia Arch

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| PKG-01 | Inventario exacto de 582 paquetes instalados | CUMPLE_METADATA | P1 | Comparación por SHA en cada nueva EROFS. |
| PKG-02 | 2 852 requisitos tienen candidato por nombre o proveedor | CUMPLE_METADATA_LIMITADO | P1 | Resolver versiones, arquitectura, SONAME y alternativas, no solo nombre. |
| PKG-03 | 100 solicitudes presentes por nombre | PARCIAL | P1 | Conciliar las 10 discrepancias con receta y binarios reales. |
| PKG-04 | Proveniencia no Arch del sistema diario | NO_CUMPLE | P1 | Construir imagen sin proveedor Arch; upstream y pilotos firmados. |
| PKG-05 | ULTRA PKG 0.4 lector, hashes y preparación UPKG | CUMPLE_LABORATORIO | P1 | Prueba paquetes reales, rutas malformadas y staging aislado. |
| PKG-06 | Composición make/zlib/bzip2 | CUMPLE_LABORATORIO | P1 | Ampliar familia, dependencias, reproducibilidad y consumidores. |
| PKG-07 | Catálogo con resolución exacta de dependencias y ABI | PARCIAL | P0 | Versiones, virtuales, conflictos, multilib y dependencias reales. |
| PKG-08 | Bootstrap completo sin pacman/repositorios Arch | NO_IMPLEMENTADO | P1 | Base esencial y toolchain upstream, firmware propietario y licencias. |
| PKG-09 | Activación transaccional UPKG/A-B en raíz nueva | PENDIENTE | P0 | Imagen firmada y prueba de fallos/reversión real; no modificar EROFS activo. |

### SUPER GRAFO

| ID | Función | Estado | Prioridad | Criterio para cerrar |
|---|---|---|---|---|
| SG-01 | Mapa actualizado y archivos de código consultados | CUMPLE_AUDITORIA | P1 | Regenerar mapa al cambiar código, guardar fecha y SHA. |
| SG-02 | Resolución de links Bash/manifest y rutas activas | PARCIAL | P0 | Detectar E/daily, scripts ejecutados y archivos instalados; test diferencias. |
| SG-03 | Señales heurísticas confirmadas por ejecución | PARCIAL | P0 | Revisar las 10 señales de seguridad, no promover falsa certeza. |
| SG-04 | Grafo de dependencias real de paquetes | PARCIAL | P1 | Integrar requisitos, candidatos, ABI y versiones como grafo externo. |
| SG-05 | Pruebas afectadas completas por fuente y cambios | PARCIAL | P1 | Vincular tests Rust internos y QEMU, no limitar a convenciones de rutas. |

## Orden recomendado de mejoras
1. P0: sincronización de E/perfil con selección verificable, pruebas físicas 0.49, ventana y menús XDG popup/subsurfaces.
2. P0: XWayland con DRI3/GLAMOR, Steam y juegos reales; no avanzar sin prueba de regreso a consola y preservación de buffers.
3. P0: revisar las diez señales de memoria/FFI, modularizar vulkan_bridge.rs, probar recursos y recuperación. Captura y memoria no deben introducir lecturas continuas.
4. P1: rutas de paquetes upstream y resolución real de versiones mediante ULTRA PKG, conservar binarios propietarios y 32/64 bits hasta equivalencia.
5. P1/P2: dock dinámico, portales, emojís, fondos animados opcionales y estética; medir RAM/CPU/GPU con tarea idéntica.

## Reproducibilidad
Fuente de inventario: evidencias/ultra-pkg-2026-12-26/provenance.json e inventario.tsv y archivo local de metadata comprobado SHA256. EROFS previo 140bce5c629cc208109a703fe49329e7d4fd2452a76fb5b94fb223f6ec1332bf; EROFS actual 10be7d771c1b7f940cbbf425889deb192b14534575837e97ca7ab7e413b964cd. La comparación de E comprobó 168 870 entradas no modificadas, inclusive la DB de paquetes. E nuevo verificado QEMU, METAL 0.49 aún pendiente. No se modificó el sistema instalado durante esta auditoría.

El script scripts/auditar_matriz_ultra.py reconstruye las tablas desde la metadata archivada de origen y las respuestas por archivo de SUPER GRAFO. El archivo CONTRATOS.tsv es un inventario de criterios de aceptación revisados manualmente, no un certificado automático. Volver a capturar inventario y SUPER GRAFO al cambiar la imagen o el árbol; registrar el resultado de cada nueva prueba. No publicar sin autorización del propietario.
