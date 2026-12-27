<p align="center">
  <img src="src/logo/ultra-tux.webp" alt="Logo ULTRA-LinuX" width="140">
</p>

<h1 align="center">ULTRA-LinuX</h1>

<p align="center"><strong>Linux personal · x86-64 · Rust · Vulkan · Wayland</strong><br>
Sistema experimental para uso diario, gaming e investigación de bajo nivel.<br>
Diseño, ingeniería e integración: <strong>Eddi Andreé Salazar Matos</strong>.</p>

<p align="center">
  <a href="#grafito">Grafito</a> · <a href="#arquitectura">Arquitectura</a> ·
  <a href="#evidencia-y-estado">Evidencia</a> · <a href="#construcción-y-pruebas">Construcción</a> ·
  <a href="#documentación">Documentación</a>
</p>

> **Estado:** distribución personal experimental con perfil PC verificado al metal. Grafito es su nuevo compositor en desarrollo; la sesión habitual continúa usando Hyprland como respaldo. No es una distribución generalista ni una versión de producción de Grafito.

## Grafito

**Grafito 0.56 Experimental instalado en A:** [instalación y evidencia](docs/GRAFITO-056-INSTALACION.md). Inicio: E, opción 9; 1 conserva Grafito 0.50 y 2 Hyprland rescate. Respaldo 0.55 en C:. 170 pruebas Rust + 47 Python; fase metal de 0.56 aún pendiente. [Contrato de DMA-BUF y caché de capacidades](docs/GRAFITO-056-LOTE-P-DMA.md), [banco integrado](docs/GRAFITO-056-LOTE-O-INTEGRADO.md), [mapa de módulos](docs/GRAFITO-056-MODULOS.json) y [108 reglas Vulkan/KMS](docs/GRAFITO-054-REGLAS-VULKAN-KMS.md). El triple buffer integrado y el bypass directo permanecen exclusivamente en laboratorio.

**Historial:** [0.53.1 Ónix/Eclipse](docs/GRAFITO-0531-ONIX-ECLIPSE.md), [0.47 XWayland](docs/GRAFITO-DIARIO-047.md), [0.46 emojis y fuentes](docs/GRAFITO-DIARIO-046.md), [0.45 diálogos](docs/GRAFITO-DIARIO-045.md).

Grafito es un compositor modular de ULTRA-LinuX, diseñado en Rust para controlar el escritorio sin sacrificar estabilidad, recursos ni independencia de sus componentes. Su política de ventanas es reutilizable fuera de Linux, mientras que los adaptadores Wayland, XWayland, Vulkan y DRM/KMS pertenecen al entorno gráfico Linux.

<p align="center">
  <img src="evidencias/compositor-rust-2026-12-25/grafito-vulkan-cristal.png" alt="Captura real del render Vulkan de la interfaz Grafito Cristal, vista de laboratorio a 1280 por 720" width="1000">
</p>
<p align="center"><em>Grafito Cristal: render Vulkan real en software, escena de diseño. Las ventanas y los controles aún no son sesiones interactivas completas.</em></p>

| **Apariencia** | **Comportamiento** |
| :--- | :--- |
| Cristal (predeterminada para el laboratorio): grafito oscuro, reflejos procedimentales y colores contenidos. | Un solo draw para la escena de diseño; material sin pase de desenfoque ni copia del framebuffer. |
| [Mate](evidencias/compositor-rust-2026-12-25/grafito-vulkan-desktop-refined.png): alternativa sobria. | El modo mate conserva los píxeles de su versión anterior. |
| [Transiciones](evidencias/compositor-rust-2026-12-25/grafito-vulkan-motion.mp4): dock 160 ms, ventana 240 ms, reflejo 320 ms. | Política por evento, alternativa de movimiento reducido y estado final sin temporizador permanente. |

La composición Vulkan de esta escena se realizó con Ash, Naga (WGSL → SPIR-V) y geometría independiente del backend. La captura y el vídeo provienen del renderizador, no de un generador de imágenes. La prueba de animación codificada a 60 Hz no demuestra rendimiento físico a 60 FPS.

### Grafito Vivo / Prisma (0.32 · laboratorio reactivo)

<p align="center">
  <img src="evidencias/compositor-rust-2026-12-25/grafito-prisma-empty.png" alt="Interfaz reactiva Grafito Vivo renderizada con Vulkan en RTX 3060" width="1000">
</p>

[Gestión adaptativa](evidencias/compositor-rust-2026-12-25/grafito-vivo-crowded.png) conserva ventanas agrupadas cuando no caben, [mitades](evidencias/compositor-rust-2026-12-25/grafito-vivo-snap.png) con Super+Numpad y [maximización](evidencias/compositor-rust-2026-12-25/grafito-vivo-full.png) sin panel. La nueva captura es real en Vulkan/RTX bajo Windows; los controles y aplicaciones son modelos del laboratorio, no una sesión instalada. [Detalle técnico](docs/ULTRA-COMPOSITOR.md).

### Backend modular

```text
Política de ventanas / entrada / audio (Rust, no_std opcional)
                    ↓
              Escena Grafito
                    ↓
           Vulkan (ruta principal)
           EGL/GLES (compatibilidad)
           Pixman (recuperación)
                    ↓
        GBM / DMA-BUF / DRM-KMS (adaptadores)
```

La conexión continua Vulkan → DMA-BUF → KMS, el control de sesión/VT, las superficies reales de las aplicaciones y el perfil UEFI exclusivo siguen en desarrollo. EGL/GBM y KMS ya se comprobaron en laboratorios separados. Grafito 0.24 consulta formatos y modificadores DMA-BUF de Vulkan y KMS; la importación y presentación física siguen pendientes.

## Arquitectura

| Capa | Responsabilidad |
| :--- | :--- |
| **Linux** | Kernel upstream configurado, gestión de hardware y módulos por perfil. |
| **Init propio en C** | PID 1, detección de hardware, supervisión, montaje y recuperación. |
| **Base Arch** | Proveedor de paquetes y compatibilidad de aplicaciones Linux. |
| **EROFS** | Imágenes de sistema de solo lectura y estado persistente separado. |
| **Rust** | Herramientas de escritorio, portapapeles, monitor de RAM, explorador y política de Grafito. |
| **Gaming** | Steam, Heronite, Proton, Vulkan, DXVK/VKD3D y MangoHud según compatibilidad. |
| **SUPER GRAFO** | Índice y análisis local de proyectos; integración privada independiente, sin publicar su código. |

ULTRA-LinuX no es BMO-X2-Remastered: comparte ideas de diseño, pero se apoya en Linux y su ecosistema. BMO-X2-R es un proyecto independiente de orquestación de sistemas.

## Independencia de Arch: ULTRA PKG

**Objetivo:** retirar Arch como proveedor de paquetes y taller de construcción, no sustituir Linux, Vulkan, Steam ni reescribir sus bibliotecas. La infraestructura de empaquetado será propia en Rust. Se conservan el init C de ULTRA, Grafito y las aplicaciones upstream.

| Inventario comprobado | Cantidad |
| :--- | ---: |
| Paquetes explícitos de la receta general | 98 |
| Paquetes específicos del perfil NVIDIA PC | 2 |
| Total explícito PC (sin extras opcionales) | 100 |
| Paquetes y dependencias del manifiesto histórico del 25 de octubre de 2026 | 562 |
| Archivos con referencias textuales directas a pacman/Arch | 10 |

No es un porcentaje de código propio ni el inventario actual del EROFS de diciembre.

### ULTRA PKG 0.1.0: primer motor probado

[Motor Rust](src/paquetes-rust/README.md) de inventario, búsqueda, auditoría y planificación de dependencias, sin crates externos ni unsafe. Lee el manifiesto histórico real: 562 entradas, 86 de los 100 nombres directos coinciden. 16 pruebas aprobadas y Clippy limpio en Windows. Solo lectura: todavía no construye, descarga ni instala paquetes.

### Retirada por etapas (pendiente)

- [ ] Motor ULTRA PKG en Rust: catálogo, dependencias, firmas, staging y transacciones, sin alias a pacman.
- [ ] Constructor propio: recetas upstream fijadas, compilación en entorno aislado y artefactos reproducibles.
- [ ] Repositorio propio: metadatos firmados, canales estable y experimental, historial y correcciones de seguridad.
- [ ] Sustituir filesystem, pambase y configuraciones específicas de Arch con contratos equivalentes de ULTRA.
- [ ] Migrar paquetes por familias: consola, red, audio, gráficos y bibliotecas de 32/64 bits sin cambiar de lenguaje por obligación.
- [ ] Reconstruir e instalar imagen sin mirrors, paquetes compilados por Arch ni pacman. Verificar QEMU, METAL, juegos y rollback.

<details>
<summary>Los 100 paquetes explícitos del perfil PC actual</summary>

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

Los selectores de versión se conservan literalmente. El fondo vivo awww/swww es opcional y el perfil genérico usa alternativas Mesa.

</details>

[Plan detallado, inventario histórico y puntos de retirada](docs/ULTRA-INDEPENDENCIA-ARCH.md).

## Evidencia y estado

| Unidad | Validación comprobada | Límite |
| :--- | :--- | :--- |
| Perfil PC (Zen 3, RTX 3060) | Arranque y uso de escritorio en hardware físico; perfil genérico de recuperación. | El rendimiento depende del equipo, controlador y carga. |
| Grafito EGL offscreen | RTX 3060 física: **44,6 MiB PSS** en reposo, **54,5 MiB PSS** con dos clientes Wayland. | No presenta al monitor ni equivale a una sesión completa. |
| Hyprland de la sesión de prueba | **159,2 MiB PSS** con aplicaciones abiertas. | Carga distinta; no equivale a un benchmark de ahorro de Grafito. |
| Wayland / XWayland | Clientes reales en QEMU, foco, entrada, cierre ICCCM, autenticación y recuperación de caída X11. | Compatibilidad completa y GPU de XWayland pendientes. |
| DRM/KMS + GBM | Scanout virtual real, tres buffers, restauración del modo anterior y captura QMP. | No implica KMS físico ni integración continua de Vulkan. |
| Vulkan | Smoke de 921.600 píxeles exactos, escenas y animación en lavapipe. | Prueba de Vulkan física y DMA-BUF pendientes. |

Las cifras PSS corresponden a memoria proporcional del proceso medido, no a RAM total del escritorio ni a VRAM. Las pruebas QEMU no sustituyen las pruebas en hardware real.

## Organización del repositorio

| Ruta | Contenido |
| :--- | :--- |
| src/ | Kernel de arranque e init, Grafito, herramientas Rust y rootfs. |
| config/ | Configuraciones y perfiles. |
| scripts/ | Automatización, pruebas, empaquetado y validaciones. [Índice de herramientas](scripts/README.md). |
| docs/ | Arquitectura, contratos y guías de uso. |
| evidencias/ | Resultados y capturas verificables, no binarios de instalación. |
| ASM/, C++/, Museo/ | Laboratorios históricos conservados. |
| build/ | Artefactos generados, cachés y respaldos locales; no editar como fuente. |
| super-grafo/ | Organización del grafo, sin código privado del motor. |

En la raíz quedan los puntos de entrada de construcción, conexión e instalación, además de Prepara tu Linux.cmd. Los ejecutores de pruebas Windows están en scripts/windows/pruebas/.

## Construcción y pruebas

El taller de construcción utiliza QEMU en Windows con WHPX o TCG, sin conectar discos físicos durante las pruebas. Para preparar el entorno y construir un kernel genérico:

```powershell
.\preparar-entorno.ps1 -Accion Iniciar
.\construir-kernel.ps1 -Accion Compilar -Perfil generico
.\construir-kernel.ps1 -Accion Estado -Perfil generico
```

Consulta los [requisitos y flujo de construcción histórico](docs/README-HISTORICO-2026-12-25.md#construcción-y-pruebas) y el [plan de arranque](docs/ARRANQUE-SIN-GRUB.md) antes de instalar una imagen. El perfil PC y el genérico se conservan separados; no se reemplazan datos persistentes ni EFI al ejecutar pruebas de Grafito.

### Laboratorio Vulkan (Linux)

Cargo y un loader Vulkan/ICD compatibles son necesarios; no requiere tomar control de la pantalla. Desde el repositorio:

```bash
cargo test --manifest-path src/compositor-rust/Cargo.toml --locked --no-default-features
cargo test --manifest-path src/compositor-rust/vulkan-lab/Cargo.toml --locked
cargo build --release --locked --manifest-path src/compositor-rust/vulkan-lab/Cargo.toml
```

Desde un directorio de salida nuevo, ejecuta el binario Linux `grafito-vulkan-lab`:

```bash
grafito-vulkan-lab --probe
grafito-vulkan-lab --interop-probe --require-gpu
grafito-vulkan-lab --smoke --require-gpu
grafito-vulkan-lab --desktop
grafito-vulkan-lab --desktop-matte
grafito-vulkan-lab --shell --key=super+kp4 --click=539,670 --key=super+kp6
grafito-vulkan-lab --desktop --motion-ms=160
grafito-vulkan-lab --desktop --motion-ms=0 --reduced-motion
```

Cada render de escritorio crea un `grafito-desktop.ppm` nuevo; usa un directorio distinto para cada captura. `--require-gpu` rechaza el backend de software. Las opciones de escritorio son herramientas de laboratorio, no una sesión de inicio instalada.

## Documentación

- [Grafito: diseño, arquitectura y evidencias](docs/ULTRA-COMPOSITOR.md)
- [Arranque sin GRUB y perfiles](docs/ARRANQUE-SIN-GRUB.md)
- [Actualizaciones y recuperación](docs/ACTUALIZACIONES-FIRMADAS.md)
- [OOM y microtirones](docs/OOM-Y-MICROTIRONES.md)
- [Plan de latencia SATA](docs/PLAN-LATENCIA-SATA.md)
- [Explorador Rust y RAM](docs/ULTRA-ARCHIVOS-RAM.md)
- [Integración local de SUPER GRAFO](docs/SUPER-GRAFO-LOCAL.md)
- [README histórico completo](docs/README-HISTORICO-2026-12-25.md) · temas anteriores, herramientas, atajos y resultados de cada hito.

## Licencias y procedencia

El código original de este laboratorio se ofrece bajo [GPL-2.0-only](COPYING). Los componentes upstream mantienen sus licencias y las condiciones propias de redistribución. La interfaz Grafito usa la tipografía Inter bajo [SIL OFL](src/compositor-rust/vulkan-lab/assets/OFL-Inter.txt); los iconos y la geometría de la escena son propios. El logo se basa en Tux de Larry Ewing, creado con The GIMP.

**Fuentes:** [Linux upstream](https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git), [Arch Linux](https://archlinux.org/), [Hyprland](https://github.com/hyprwm/Hyprland), [Smithay](https://github.com/Smithay/smithay), [Ash](https://github.com/ash-rs/ash), [drm-rs](https://github.com/Smithay/drm-rs).

**Referencias visuales:** [Apple Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines/), [GNOME HIG](https://developer.gnome.org/hig/), [KDE HIG](https://develop.kde.org/hig/), [COSMIC UX](https://system76.com/cosmic/ux) y [Fluent Motion](https://learn.microsoft.com/en-us/windows/apps/design/motion/). No se incluyen assets propietarios de esos escritorios ni el código privado de SUPER GRAFO.

### ULTRA PKG 0.2.0: auditoría actual

La copia verificada de la imagen de diciembre registra **582 paquetes, 2.852 dependencias obligatorias y 430 relaciones con proveedores por nombre**. 90 de los 100 nombres de receta están presentes; 492 registros son adicionales, no candidatos automáticos a borrado. La lectura se realizó en QEMU aislado y el parser Rust conservó versiones, restricciones, opcionales, proveedores, conflictos y reemplazos. No verifica todavía la satisfacción de versiones ni valida recetas upstream. **20 pruebas Rust, Clippy limpio.** [Inventario completo](evidencias/ultra-pkg-2026-12-26/inventario.tsv). Sin cambios de arranque.

### ULTRA PKG 0.3.0: primer paquete independiente

Construido bzip2 desde la fuente oficial firmada, dos compilaciones reproducibles en QEMU. Formato UPKG validado por Rust, 21 entradas y 270.895 B. Índice Ed25519 de laboratorio rechaza clave, firma, versiones antiguas, caducidad y artefacto alterados. Staging Linux comprobado sin tocar el sistema actual. 24 pruebas y Clippy Windows/Linux. La toolchain y glibc todavía proceden de la imagen de transición; la independencia completa requiere bootstrap y validación de las familias restantes.

### ULTRA PKG 0.4.0: familia base

Make bootstrap desde fuente sin un Make de Arch, zlib 1.4 (111/111 símbolos antiguos) y bzip2-u2 (18/18 rutas y 35/35 símbolos) se compusieron en una raíz de prueba de 43 entradas. Catálogo firmado de laboratorio generación 2 probado, rechazo de colisiones. Python utilizó ambas bibliotecas nuevas. El sistema instalado no cambió.

### Familia de compresión completa en QEMU

Seis UPKG, 788 entradas en una raíz nueva: Make, bzip2, zlib, LZ4, XZ y Zstd. **970 símbolos antiguos conservados**; zstd 25/25 rutas registradas, pzstd y CMake probados; XZ incluye español y sus 25 idiomas anteriores. Los cinco compresores y Python funcionaron juntos con las bibliotecas nuevas. Catálogo de laboratorio generación 3; [evidencia](evidencias/ultra-pkg-compression-2026-12-26/). La toolchain y glibc todavía son transicionales, el arranque actual no se modificó.

### Grafito Obsidiana 0.48 (candidata visual)

Material oscuro, reflejo contenido, dock y tipografía más sobrios. [Diseño, referencias y validación](docs/GRAFITO-OBSIDIANA-048.md). Render real Vulkan LAB en RTX 3060, regresión Linux QEMU aprobada y perfil 0.48 activo en ULTRA; prueba física pendiente.
