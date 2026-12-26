# Grafito diario 0.47 — XWayland bajo demanda

Eddi Andreé Salazar Matos · 26 diciembre 2026. Candidato local, 0.46 continúa activo en A:. No se modificó EFI, EROFS, datos, Hyprland ni el perfil Steam.

## Integración Rust

- Feature xwayland en KMS, dependencias fijadas en Cargo.lock (ocho adicionales, versiones coinciden con el laboratorio Wayland previo).
- NativeSession no inicia XWayland por defecto. Solicitud explícita del lanzador Steam (X11) habilita servidor rootless y XWM; DISPLAY/XAUTHORITY solo llegan a ese hijo. No se exportan globalmente. Runtime privado, Xauthority 0600, cookie aleatoria por sesión y sin listener TCP. Arranque acotado 8 s.
- Canal calloop se incorpora a la espera/pump de la sesión nativa. Si Steam termina y no hay ventanas X11, se solicita cierre tras 30 s; el ensayo Xlib verifica cierre/reinicio explícito, no los 30 s ni el cliente Steam real.
- Cierre: eliminar el token fuente XWayland explícitamente, romper referencias fuertes de calloop y cerrar el duplicado del endpoint Unix XWM propio mediante shutdown. Despierta su hilo de eventos y permite drenar el canal; recuperar el estado Wayland sin matar procesos externos. Si hay timeout se registra; no se silencian errores.
- El primer candidato dibujaba X11, pero el banco detectó socket y lock residuales. Se corrigió el token y se validó reinicio, pero persistía timeout del canal. Se añadió dispatch/flush y finalmente cierre del endpoint privado. El banco final exige que NO ocurra timeout y que no quede socket, lock ni proceso XWayland.

## Banco QEMU y Linux

- 47 pruebas internas KMS y 8 del adaptador Wayland/X11 (55 total), 0 fallos. Cinco pruebas reservadas con clientes reales GTK/Xlib y Vulkan software, 5/5.
- Xlib autenticado pinta 675180 píxeles del cliente en atlas nativo, sin lectura de framebuffer físico; sin cookie y cookie errónea rechazadas, ausencia listener TCP, ventana desmapea, dos ciclos de servidor con nueva cookie, dos eventos X11_DISCONNECTED, Wayland sigue vivo y nuevo GTK mapea. Cero timeout de canal; socket/lock/proceso ausentes al final.
- Mantiene ensayo de emoji (5 secuencias y 8 iconos), gestos, diálogos, dock, portapapeles sintético y 1080p. 8 flips GPU virtual a 75.01 FPS activos, p50/p95 13ms; recuperación PASS. No es rendimiento físico de RTX.
- XWayland en modo software (GLAMOR/DRI3 desactivados) para la primera integración. No se abrió Steam ni se ejecutaron juegos, no hay validación de Vulkan/GLX de clientes X11 ni paridad completa con Hyprland. Popups XDG y override-redirect, dock dinámico y DRI3 quedan pendientes.
- [Informe QEMU](../evidencias/grafito-047-qemu-2026-12-26/report.txt), [unidades KMS](../evidencias/grafito-047-qemu-2026-12-26/kms047-v4.log), [unidades Wayland](../evidencias/grafito-047-qemu-2026-12-26/wayland047-v4.log), [hashes del candidato](../evidencias/grafito-047-qemu-2026-12-26/profile-047-sha256.json).

## Próximo paso física

Perfil stage `build/grafito-047`; `scripts/preparar_grafito_047.py` genera manifiesto, comprueba 0.46, instancia perfil separado, instala/activa solo por flags explícitos. Ambas sintaxis Bash verificadas. Antes de probar Steam, verificar versión vigente de XWayland instalada y usar candidato de prueba, mantener 0.46 y Hyprland. Primero validar GUI con Steam (X11) del lanzador; si falla guardar reporte. DRI3/GLAMOR en RTX y juegos requieren una fase propia.
