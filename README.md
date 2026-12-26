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

### Grafito Vivo / Prisma (0.31 · laboratorio reactivo)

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
