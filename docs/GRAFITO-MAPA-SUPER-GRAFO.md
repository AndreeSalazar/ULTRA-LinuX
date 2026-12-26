# Grafito: mapa de arquitectura con SUPER GRAFO

Eddi Andreé Salazar Matos · 26 diciembre 2026. ULTRA commit 21cfac4; SUPER GRAFO commit 17294c8. Se ejecutó el binario Rust de SUPER GRAFO por MCP (sin interfaz ni modelo neuronal externo), y su función oficial guardar. [Mapa de ULTRA](../super-grafo/MAPA.md) · [Mapa JSON](../super-grafo/mapa.json) · [70 consultas por archivo](../super-grafo/grafito-file-map.json).

## Cobertura real

ULTRA: 2981 archivos indexados, 352 fuentes leídas, 155 conexiones locales y cero ciclos detectados, sin recorte de los límites. 2449 referencias sin destino local: dependencias externas, macros, importaciones no resueltas o enlaces que el análisis no interpreta. No son necesariamente errores. Grafito: 78 archivos indexados en ámbito aislado, 70 consultas individuales de fuentes y manifiestos, 56 relaciones locales. 41 consultas con sección de vecinos léxicos; 29 lectores de otras dependencias. 154 señales: 10 de Seguridad (5 mem::zeroed y 5 slices de punteros), 144 de Elegancia. No equivalen a UB demostrado; revisar invariantes con pruebas. No hay diagnóstico GCC/SARIF aplicado en esta revisión.

El mapa de ULTRA completo reconoce 6 crates en 3 capas. Cinco corresponden a Grafito: **ultra-compositor-core** (base); ultra-compositor-render, grafito-vulkan-lab y grafito-wayland-lab (usan núcleo), grafito-kms-lab (usa núcleo y Wayland). ultra-pkg es independiente. La primera ejecución del mapa de la subcarpeta de Grafito omitió ultra-compositor-core por un defecto del generador save.rs (excluía Cargo.toml raíz). Eddi solicitó corregir SUPER GRAFO, se arregló y pasaron 87 pruebas. El [mapa de Grafito regenerado](../src/compositor-rust/super-grafo/MAPA.md) reconoce los 5 crates en 3 capas, incluido el núcleo raíz con 11 archivos y 2667 líneas; KMS figura en capa 2. Se conserva la salida original local y se elimina únicamente la ruta absoluta del encabezado JSON para portabilidad.

## Relaciones de ejecución complementarias

SUPER GRAFO léxico identifica módulos, pero omite llamadas por IPC, scripts, namespaces, #[path] y muchas importaciones entre crates. Confirmado manualmente sobre el código fuente:

```mermaid
flowchart TD
    A["ULTRA BusyBox / menu E"] --> S["daily-046.sh / seat-supervisor.sh"]
    S --> K["grafito-kms-lab / main.rs"]
    K --> V["vulkan_bridge.rs · Vulkan + DMA-BUF + KMS"]
    K --> P["native_app.rs · procesos / IPC"]
    V --> W["wayland-lab / NativeSession"]
    W --> C["ultra-compositor-core · ventanas / foco / dock"]
    W --> X["Smithay: Wayland / XDG / entrada"]
    P --> G["GTK editor / launcher / settings / emoji"]
    P --> B["Brave Wayland / terminal / archivos"]
    X -. "NO integrado en NativeSession" .-> Y["x11.rs / XWM / xauth.rs / close_worker.rs"]
    Y -. "compatibilidad pendiente" .-> T["Steam y clientes X11"]
    C --> U["shell_scene.rs · dock / panel"]
    V --> H["DRM/KMS · RTX 3060 · monitor"]
```

### Ruta de XWayland

- wayland-lab/Cargo.toml tiene feature opcional xwayland, habilita Smithay/XWM y x11rb; KMS no activa esa feature. NativeSession::new_with_mode (native.rs:97-98) crea X11State con enabled=false. NativeSession::pump (:326) solo acepta/dispatch Wayland; wait_for_activity espera listener, Wayland e input, sin integrar calloop XWM.
- x11.rs:62 ya implementa XWayland::spawn y X11Wm; se limita explícitamente a laboratorio, display fijo, software y sin GLAMOR. xauth.rs prepara Xauthority privado y enlace al ejecutable actual; el punto de entrada del KMS debe adaptarse al wrapper antes de reutilizarlo. close_worker.rs aporta cierre acotado. No se puede habilitar solamente DISPLAY; integrar ciclo de vida, Xauthority, XWM, focus, shutdown, buffers y DRM/DMA-BUF.
- Steam METAL 0.46: verifica instalación y falla XOpenDisplay; no prueba que el cliente o un juego funcionen. XWayland bajo demanda debe mantener seguridad, sin -ac, sin cambios globales de DISPLAY, sin puente indiscriminado de portapapeles. Probar cliente X11 real primero, luego GPU/DRI3 y Steam.

### Ruta de popup y dock

- lib.rs:859-864 llama send_popup_done al crear/recolocar un popup XDG: lo descarta en lugar de administrarlo; es un candidato concreto para el comportamiento extraño al cargar archivos. Diferenciar popup, diálogo toplevel y portal con prueba reproducible. X11 override-redirect (x11.rs:198) también pendiente.
- dock.rs identifica lista cerrada de siete apps por app_id y títulos conocidos; NativeSession::dock_identity (:254) solo reconoce XDG, no X11; dock_status (:264) registra cantidad/minimizadas/foco, activate_dock_app funciona con clientes reconocidos. native_app.rs tiene lanzamientos por flags; shell_scene representa los siete iconos. El dock debe incorporar identidad de ventanas WM_CLASS/app_id, entradas .desktop, agrupación y eventos de lanzamiento y cierre, no solo iconos pintados.
- Emoji 0.46 fuente física confirmada por GRAFITO_EMOJI_FONT; usuario reporta que sonrisa concreta falla. Verificar contexto exacto (selector vs app) antes de cambiarlo.

## Métrica física de 0.46

Informe local de sesión terminada: 1920x1080, 74973 mHz nativos, 15264 intervalos activos, 70.84 FPS activos, p50 13 ms y p95 26 ms, 503 gaps lentos/idle; recuperación de consola PASS. PSS compositor 157766 KiB (~154 MiB), sistema 1463 MiB al final, CPU 2%. No es benchmark idle ni prueba comparativa con Hyprland. No se modificó el perfil instalado durante este mapa.

## Orden de ejecución

1. NativeSession XWayland: feature + ciclo de eventos + wrapper y Xauthority, cliente X11 real y salida limpia.
2. Menús XDG y subsurfaces con posiciones, foco y clipping; comprobar selector de archivos real.
3. Dock dinámico por identidad, agrupación, indicadores/acciones y icono real. Añadir Steam solo cuando exista XWayland funcional.
4. Validar GPU/DRI3, Steam/Heronite en METAL, comparar PSS/VRAM/latencia; revisar señales de Seguridad de SUPER GRAFO sin convertir una heurística en fallo confirmado.

`super-grafo/orden.json` permite abrir el proyecto en SUPER GRAFO, vista Grafo; no se abrió ninguna ventana.

## Mapa del servidor XWayland upstream

En el laboratorio independiente de SUPER GRAFO se verificaron los tarballs oficiales 24.1.14 y 24.1.15. El analizador corregido obtuvo 740 archivos indexados, 678 consultas C/H completas (sin errores ni recorte), 297970 líneas y 2694 enlaces locales. El backend hw/xwayland es 35 C/H y 18409 líneas; se relaciona con el núcleo DIX, OS, Present, DRI3, GLX y otras extensiones. Este mapa orienta un futuro port Rust por contratos, pero no reemplaza el servidor ni prueba compatibilidad con Steam. No se instaló ni ejecutó código upstream.
