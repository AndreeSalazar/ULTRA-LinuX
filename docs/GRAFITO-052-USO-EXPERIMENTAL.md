# Grafito 0.52 — experimental

- Estable 0.50 intacto. Menú E: 1 estable, 9 experimental, 2 Hyprland rescate.
- Vulkan nativo: capacidades GPU y tiempos de arranque; sin modificar el controlador.
- Recuperación SYN_DROPPED, registro de salida, prioridad de juego y Explorer probada con cliente X11.
- Portapapeles bidireccional, historial, fijación y pausa. X11 no aísla por aplicación; transferencias INCR/propietarios bloqueados siguen siendo riesgos.
- Audio: hasta 500% por confirmación manual, controles seguros, detección PipeWire/WirePlumber; HRTF real no validado.
- Capturas Vulkan offscreen 1080p en RTX 3060, no fotografías del monitor.

## Pruebas

67 pruebas Rust (58 KMS y 9 Wayland), 8 integraciones QEMU, compilación sin XWayland. Comparación de imagen: 168882 entradas intactas, 13 autorizadas. QEMU incluye esperas artificiales de diagnóstico. Pendiente confirmar Dying Light 2, Explorer simultáneo, FPS/latencia, arranque y audio sobre Linux físico.

SHA256 de la imagen 0.52: 3340c9ef31102f37ae8ad02c9481cc751c1e69565dc89e62360bca91179a2c3e. Base dual 0.51 respaldada en C: a52ead6585a0dfec5fb0ae2a9ad76ed11b700a8ee06cfedfb95d7ceb2d6ee8d9.
