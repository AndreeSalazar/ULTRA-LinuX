# ULTRA PKG: Independencia de Arch

25 de diciembre de 2026. Proyecto de Eddi Andreé Salazar Matos.

## Alcance

El objetivo es sustituir Arch como proveedor y taller, no suplantar proyectos independientes. ULTRA conserva Linux, Vulkan, glibc, Vulkan ICD, Rust, Steam, Proton, PipeWire y aplicaciones upstream. Los binarios propietarios que no se pueden reconstruir desde fuente (como NVIDIA userspace o Steam) se obtendrán directamente de proveedores autorizados, con sus versiones, licencias y hashes registrados.

La [receta base](../scripts/build-baseline.sh) tiene 98 solicitudes generales + dos NVIDIA; awww/swww es opcional. El [manifiesto histórico de 25 de octubre](../evidencias/main-integrado/2026-10-25/sistema-paquetes.txt) incluye las 562 entradas con versiones, no es el inventario actualizado de la imagen de diciembre. No repetir la lista como si fuera un resultado actualizado.

### 100 paquetes solicitados en perfil PC

```text
filesystem  glibc  bash  coreutils  grep
sed  less  cage  alacritty  seatd
systemd  ttf-dejavu  ttf-jetbrains-mono  util-linux  shadow
perf  hyprland=SERIE  fuzzel  waybar  thunar
mousepad  dbus  tzdata  chrony  swaybg
librsvg  nss  alsa-lib  libcups  libxcomposite
libxdamage  libxrandr  ca-certificates  curl  openssl
python  iproute2  dhcpcd  ethtool  linux-firmware-realtek
papirus-icon-theme  otf-font-awesome  mako  libnotify  pipewire
pipewire-audio  pipewire-alsa  pipewire-pulse  wireplumber  alsa-utils
pavucontrol  swh-plugins  kmod  steam  umu-launcher
lib32-libpulse  lib32-alsa-plugins  lib32-libxtst  lib32-libxrandr  gawk
procps-ng  vulkan-tools  e2fsprogs  mesa-utils  vulkan-validation-layers
xdg-desktop-portal-gtk  gnome-keyring  libsecret  xdg-utils  desktop-file-utils
zenity  gvfs  xdg-user-dirs  ristretto  pragha
obs-studio  xdg-desktop-portal-hyprland  qt6-wayland  pipewire-jack  mangohud=0.8.4-1
lib32-mangohud=0.8.4-1  rustup  gcc  clang  bubblewrap
git  pkgconf  grim  slurp  wl-clipboard
cliphist  python-pillow  python-gobject  gtk3  gtk-layer-shell
libdbusmenu-gtk3  webkit2gtk-4.1  libxkbcommon-x11  nvidia-utils=$nv_ver  lib32-nvidia-utils=$nv_ver
```

### 10 referencias directas del taller y código

- `scripts/actualizar-escritorio.sh`
- `scripts/actualizar-main.sh`
- `scripts/build-baseline.sh`
- `scripts/instalar-carpetas.sh`
- `scripts/instalar-eww.sh`
- `scripts/instalar-waybar-lua.sh`
- `scripts/limpiar-taller-compilacion.py`
- `scripts/probar_grafito_wayland_qemu.py`
- `src/rootfs/bin/ultra-informe-gpu`
- `src/rootfs/terminal-rust/retirar-foot.py`

La coincidencia textual no implica que los diez archivos invoquen pacman en ejecución. Clasificar cada uno como construcción, actualización, diagnóstico, eliminación o prueba. Auditar filesystem, pambase, configuración, base de datos de paquetes, mirrors, firma y llavero de Arch; reemplazar sus funciones sin romper permisos ni ABI. Pacman no figura como paquete instalado en el manifiesto histórico, aunque sí se utiliza para construirlo.

## Fases de sustitución (propuestas, no entregadas)

| Etapa | Resultado | Validación requerida |
| :--- | :--- | :--- |
| 0 | Inventario directo, transitivo y origen | Manifiesto reproducible de la candidata; no confundir histórico con actual. |
| 1 | Motor Rust ULTRA PKG inicialmente solo lectura | Parseo estricto, resolución y ciclos/conflictos, plan sin mutar la raíz. |
| 2 | Formato y constructor ULTRA | Fuentes/versiones/hashes, permisos, extracción segura, entorno aislado, builds reproducibles. |
| 3 | Repositorio local y confianza | Índices firmados, caducidad/versiones, historial, revocación y protección contra actualizaciones antiguas no autorizadas. |
| 4 | Base esencial upstream | Bootstrap aislado, toolchain y bibliotecas fundamentales, estructura filesystem/PAM propia. |
| 5 | Familias de usuario y gaming | Red, audio, USB, GTK/Qt, XWayland, Vulkan, 32/64 bits NVIDIA/AMD con ABI verificada. |
| 6 | Imagen EROFS autónoma | Firma, arranque limpio, rollback, fallos de energía/espacio, datos preservados, QEMU y METAL. |
| 7 | Retirar proveedor Arch del taller | Build independiente sin mirrors, paquetes Arch ni pacman; mantener imagen previa de rescate. |

Comandos propuestos: ultra pkg inventario, buscar, plan, construir, instalar, actualizar, verificar. Las mutaciones deben preparar una nueva raíz en staging, no escribir sobre EROFS activa. Reutilizar las garantías del [canal firmado](ACTUALIZACIONES-FIRMADAS.md) y trabajo A/B existente sin declarar recuperación física que aún no se ha validado.

## No sorpresas

- No migrar los 562 de golpe. Priorizar catálogo/gestor y luego aprovisionamiento directo por familias.
- Control de rutas de extracción, enlaces que escapen de raíz, archivos duplicados, tamaños, firmas inválidas, dependencias rotas e interrupciones.
- Verificar ABI, SONAME, módulos/usuariospace NVIDIA de la misma versión, bibliotecas multilib y dependencias de juegos. Conservar Hyprland de rescate.
- Medir latencia, memoria, FPS y compatibilidad con cargas equivalentes. Independencia no garantiza rendimiento adicional.
- Mantener fuentes, hashes, licencias y avisos upstream; claves privadas fuera del repositorio. No hacer push ni tocar A:, EFI, datos o EROFS instalada hasta validar y autorizar despliegue.

Referencias: [LFS](https://www.linuxfromscratch.org/lfs/), [pacman](https://man.archlinux.org/man/pacman.8), [Reproducible Builds](https://reproducible-builds.org/docs/definition/), [TUF](https://theupdateframework.io/docs/security/).

## Avance 0.1.0 (26 de diciembre UTC)

El [motor Rust](../src/paquetes-rust/README.md) permite auditar el manifiesto real y calcular planes sintéticos de dependencias exactas sin ejecutar pacman. 13 pruebas unitarias + 3 de CLI, Clippy sin advertencias. Comparación histórica: 86 coincidencias, 14 nombres no presentes en octubre y 476 adicionales; no se interpretan como candidatos a borrado. Los hashes del catálogo son declaraciones aún no verificadas contra artefactos. Pendientes: inventario actual con dependencias, formato de paquete y constructor. A: intacto.

## Avance 0.2.0: inventario de la imagen de diciembre (26 dic. 2026)

El banco `scripts/inventario_ultra_qemu.py` verifica SHA-256 de la partición EROFS de la copia GPT que arrancó el menú Grafito, igual al hash de la imagen instalada, y extrae únicamente los archivos de metadatos `desc` en una VM WHPX de 2 hilos/2 GiB, sin red ni discos físicos. `scripts/preparar_desc_ultra.py` valida el SHA del archivo, sus límites y entradas regulares, sin ejecutar scripts ni extraer rutas arbitrarias. El comando Rust `importar-db DESC_DIR` interpreta estos metadatos sin Pacman.

| Elemento | Resultado |
| --- | ---: |
| Paquetes registrados en la EROFS actual | 582 |
| Solicitudes directas de receta presentes | 90 de 100 |
| Otros registros (no implica eliminación) | 492 |
| Dependencias obligatorias declaradas | 2.852 |
| Dependencias con candidatos por nombre virtual | 430 |
| Nombres sin candidato | 0 |
| Dependencias opcionales | 316 |
| Proveedores declarados | 719 |
| Conflictos / reemplazos | 59 / 69 |

En comparación histórica: 23 nombres nuevos y 3 nombres que ya no aparecen. Los 10 nombres directos ausentes son alacritty, gvfs, obs-studio, pipewire-jack, pragha, python-gobject, qt6-wayland, ristretto, swh-plugins, xdg-desktop-portal-hyprland. Algunos pueden estar instalados fuera del registro, renombrados o retirados; esto no demuestra ausencia del ejecutable. El campo REASON tiene 494 registros con valor 1 y 88 sin campo: se conservan como desconocidos, no se inventa su intención.

**Alcance:** coincidencias por nombre, no resolución de versiones, ABI, firmas ni orígenes verificados; las URLs son declaraciones de metadatos, no recetas calificadas. No se ejecutó ningún instalador ni se alteraron A:, EFI, Grafito o la EROFS. [Inventario completo](../evidencias/ultra-pkg-2026-12-26/inventario.tsv), [proveniencia](../evidencias/ultra-pkg-2026-12-26/provenance.json). 20 pruebas Rust aprobadas, Clippy limpio. Próximo: catálogo de fuentes independientes con versiones/licencias y SHA verificados, resolver proveedores y versiones de forma explícita, constructor aislado.

## Avance 0.3.0: primer paquete construido directamente desde upstream

**bzip2 1.0.8-u1** es un piloto, no un reemplazo instalado de `bzip2 1.0.8-6` de Arch. La fuente oficial de [Sourceware](https://sourceware.org/bzip2/downloads.html) se verificó contra su [SHA-512 publicado](https://sourceware.org/pub/bzip2/sha512.sum) y firma PGP, con llave pública fijada por SHA-512 y huella primaria EC3CFE88F6CA0788774F5C1D1AA44BE649DE760A. El firmante es la subllave 12768A96795990107A0D2FDFFC57E3CCACD99A78. GPG verificó matemáticamente la firma; la llave se obtuvo del sitio oficial, no se le otorgó confianza global.

- Fuente SHA-256: `ab5a03176ee106d3f0fa90e381da478ddae405918153cca248e682cd0c4a2269`.
- Dos compilaciones QEMU aisladas con GCC 16.2.1, UID 1000, sin red ni discos físicos, seis comparaciones de compresión/descompresión en cada una; SHA idéntico de payload TAR `627588a06d6d58487a31c1e42a7a63fde5948e8bb3e6a542ab7dc0fa9e9a3a61`. Se conserva el aviso upstream de GCC sobre fchown, no una falsa compilación sin advertencias.
- UPKG v1: **270.895 B, 21 entradas**, SHA-256 `3b1bbf8942041d8ab12d486be7173a02d3cc5713d34b561942fd67dbd8535ecd`. Manifest y bytes ordenados; validación de cada SHA, límite de tamaño, rutas de usr seguras y enlaces solo a archivos hermanos; rechaza setuid, duplicados, escapes, datos extra, corrupción.
- Índice Ed25519 de laboratorio: verifica clave pública fijada, generación mínima, expiración, firma, identidad del UPKG y SHA/tamaño. Rechazó clave ajena, firma alterada, generación antigua, expiración, artefacto alterado e identidad falsa. No se distribuye una clave privada ni se confía en la llave temporal de laboratorio para producción.
- Rust ELF MUSL probado en QEMU: preparación solo en directorio nuevo como UID 1000; comprueba hash completo, escribe archivos/correctos modos, enlaza, comprueba roundtrip real del ejecutable preparado; rechaza destino existente y hash falso. El hash de /usr/bin/bzip2 de la base quedó igual. No activa la nueva raíz ni ejecuta scripts de instalación.
- 24 pruebas Rust (20 unitarias + 4 CLI), Clippy Windows y Linux sin advertencias. ELF final 628832 B SHA `e430a62a0f04e52ca782871085a89ff5edfec32e19f2eb6c86a28dc985000bb5`.

**Límite real:** se usó el GCC y glibc de la imagen de transición. El ELF bzip2 requiere libc.so.6 y libbz2.so.1.0; el cargador proviene de la base actual. Es un paquete fuente independiente del archivo binario de Arch, no un bootstrap autónomo y no se ha auditado todavía cada archivo del paquete Arch anterior. Próximo: exportar archivos/SONAME y comparar cobertura; construir bibliotecas fundamentales por familia y definir bootstrap propio de libc/binutils/GCC; después formar una imagen EROFS candidata separada, probar servicios, juegos y METAL, firmar e integrar rollback. Nunca eliminar el sistema de rescate antes de validarlo.
