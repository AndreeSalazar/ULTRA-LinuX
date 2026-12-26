# Auditoría integral de ULTRA-LinuX con SUPER GRAFO

26 de diciembre de 2026, 07:58–08:00 Lima. Autor del proyecto: Eddi Andreé Salazar Matos.

## Estado real

Se auditó el repositorio y su árbol de trabajo, no el código completo del kernel Linux upstream ni las bibliotecas binarias de terceros. Al iniciar el mapa, HEAD local era e0618f6 (Grafito 0.48), pero el árbol incluía el código aún sin commit de 0.49 y del menú E. Los cambios 0.49 fueron preservados sin publicar por petición del usuario.

| Medida | Resultado |
|---|---:|
| Entradas indexadas / archivos | 3 355 / 3 019 |
| Fuentes leídas | 359 |
| Enlaces léxicos locales | 157 |
| Referencias sin destino local | 2 506 |
| Ciclos detectados | 0 |
| Crates Cargo | 6, en 3 capas |
| Rust dentro de esos crates | 19 725 líneas |
| Evidencias / código src / scripts / docs | 2 101 / 395 / 223 / 257 archivos |

Los enlaces y ciclos son del modelo léxico; no certifican el grafo dinámico, scripts, FFI o todas las dependencias externas. El índice no fue recortado. La mayor parte de los 3 019 archivos son evidencias, no componentes residentes. Inventario complementario de src, scripts, C++ y ASM: 63 archivos Rust (~20 999 líneas), 84 C y 16 cabeceras (~7 058 líneas), 183 Python (~22 101), 70 shell (~3 274), 84 helpers sin extensión (~11 884), 5 C++ y 4 cabeceras C++ (~1 418). Incluye pruebas/laboratorios y puede contener código no ejecutado.

## Capas y contratos

| Capa | Implementación / estado | Dependencia o cuidado |
|---|---|---|
| Arranque | EFI y kernel Linux configurado; init PID 1 propio C, BusyBox exterior, detección de particiones, EROFS y datos persistentes | Linux y módulos NVIDIA/AMD; no se afirma kernel escrito desde cero. |
| Raíz y separación | ultra-raiz usa namespace y pivot_root; ultra-entrar ofrece chroot de diagnóstico | Mantener aislamiento de GPU/usuario y no exponer /bmo a aplicaciones. |
| Entrada al escritorio | Menú E empaquetado 0.49; 8 opciones, versión real visible; fallback Hyprland/Cage/consola | Antes E iniciaba 0.39 aunque daily.sh era 0.49. Verificar ambas rutas en cada release. |
| Grafito | Núcleo Rust, Wayland/Smithay, Vulkan DRM-KMS/DMA-BUF, ventanas/dock, captura/emoji, perfiles y fondos estáticos | Clientes X11 de software: GLAMOR/DRI3 pendientes. Menús XDG popup ahora se descartan, subsurfaces y portals requieren madurez. |
| Servicios | Audio PipeWire/WirePlumber, D-Bus, seatd, udev, herramientas propias de sesión y diagnóstico, 7 helpers Rust independientes | No reemplazar upstream por reescritura solo por idioma. Medir PSS/latencia de pares equivalentes. |
| Compatibilidad gaming | Steam, Heroic/Heronite, Proton/UMU, bibliotecas 32/64, driver propietario NVIDIA | Esta auditoría no certifica todos los juegos ni Steam acelerado en Grafito. |
| Paquetes | ULTRA PKG 0.4.0 experimental en Rust; inventario, planes, verificación SHA-256, staging y composición | El builder todavía usa pacman y repositorios Arch. No existe aún bootstrap autónomo probado. |

El paquete EROFS nuevo se arrancó en QEMU, menú mostró 0.49, binario verificado. Se compararon 168 870 entradas fuera de 12 rutas permitidas; contenido de archivos regulares (5 444 217 710 bytes), permisos, UID/GID, xattrs, symlinks y hardlinks intactos. Imagen activa SHA 10be7d771c1b7f940cbbf425889deb192b14534575837e97ca7ab7e413b964cd; original SHA 140bce5c629cc208109a703fe49329e7d4fd2452a76fb5b94fb223f6ec1332bf respaldada. EFI, datos y daily.sh conservados. Verificación METAL del menú nuevo pendiente.

## Dependencia Arch: cifra verificable, no porcentaje inventado

La captura de metadata de paquetes del 26 de diciembre corresponde exactamente a la imagen original de SHA 140bce5c...; la comparación completa prueba que esos metadatos siguen intactos tras E.

- 582 registros: 540 x86_64 y 42 any; 494 marcados como dependencias y 88 sin motivo especificado. No asumir que esos 88 son todas las directas.
- 2 852 relaciones obligatorias; 430 con candidato por proveedor, cero nombres sin candidato. Versiones/ABI todavía no resueltas por este conteo.
- 90 de las 100 solicitudes de receta PC aparecen como nombres de paquete en metadata. Diez faltan; ello no demuestra que los archivos o funcionalidades estén ausentes. Revisar después proveedor alternativo, archivos propios y nuevas recetas.
- Tamaño instalado declarado en metadata: 4,59 GiB (no RAM ni tamaño comprimido); destacan nvidia-utils ~948 MiB y lib32-nvidia-utils ~563 MiB, GCC/LLVM y WebKit. No retirarlos a ciegas: gaming y toolchains los requieren.
- No consta pacman ni paquetes de llavero Arch en metadata del sistema; sí filesystem, pambase, glibc, systemd, Hyprland, XWayland, PipeWire, Steam, NVIDIA. Arch sigue siendo el proveedor de construcción porque build-baseline.sh invoca pacman y sus repositorios. ULTRA PKG ya tiene un piloto de paquetes propios make/zlib/bzip2, aún no sustituye la imagen completa.

## Señales y riesgos

SUPER GRAFO señaló 10 de Seguridad, 163 de Elegancia, 0 de Rendimiento y 22 casos deliberados. No equivale a 10 vulnerabilidades ni ejecución defectuosa. El mapa señala 5 archivos: direct_present.rs, prisma_render.rs, native_input.rs, capture.rs y vulkan_bridge.rs. Las alertas peligrosas son mem::zeroed en structs libc y from_raw_parts sobre buffers de Vulkan (cuatro ocurrencias en pruebas offscreen, una en captura explícita). Revisar invariantes de inicialización, longitud, mapeo, fence y vida útil; no declarar UB sin demostrarlo. La cobertura UB histórica en esta ejecución figura sin evidencia y revisión pendiente porque el motor Linux no está instalado en Windows. Esto no borra pruebas anteriores: significa que la consulta actual no puede certificar runtime.

La concentración más clara: vulkan_bridge.rs 2 080 líneas y 49 señales, lib.rs de Wayland 1 497 líneas, core 1 228, shell_scene 1 160. Modularizar con tests antes de mover responsabilidades. El mapa no reconoce aún las llamadas Bash entre E, launcher y supervisor, lo que explica por qué la ruta activa antigua no se detectó solo con el grafo. Añadir relaciones de shell/manifest al mapa es alta prioridad para SUPER GRAFO.

## Hoja de ruta ordenada

1. **E y actualizaciones**: una única versión verificada entre perfil diario y menú; sincronizar bundle y respaldos. Diseñar luego un puente de perfil firmado que evite recompilar EROFS cada vez; no ejecutar scripts arbitrarios desde FAT.
2. **Grafito diario**: xdg_popup, subsurfaces, foco/grabs y diálogos/portal; dock con app_id y WM_CLASS, lista de ventanas reales, DRI3/GLAMOR y prueba Steam/Heronite. Medir en metal 1920×1080@74.97 Hz, FPS p95, PSS y cero parpadeo.
3. **Seguridad/estructura**: reducir vulkan_bridge.rs en módulos de recursos, render y presentación; anotar SAFETY de FFI y probar errores, fences, recuperación VT y recursos.
4. **Independencia Arch**: catalogar procedencia real y dependencias transitivas, construir familias pequeñas upstream con ULTRA PKG; resolver proveedores/versiones, índices firmados, bootstrap glibc y toolchains, imagen A/B y validación. Mantener Linux, Vulkan, drivers, audio y aplicaciones upstream.
5. **SUPER GRAFO**: agregar detección de enlaces Bash/cambios de manifiestos y datos de runtime, para distinguir fuente, imagen publicada y perfil realmente activo.

## Evidencia
- Mapa regenerado: ../super-grafo/MAPA.md y mapa.json.
- Datos: ../evidencias/super-grafo-ultra-2026-12-26/.
- E: ../evidencias/ultra-e-menu-2026-12-26/report-boot.txt; installation.json.
- Paquetes: ../evidencias/ultra-pkg-2026-12-26/inventario.tsv y provenance.json.
- 0.49: ../evidencias/grafito-049-qemu-2026-12-26/report.txt.
