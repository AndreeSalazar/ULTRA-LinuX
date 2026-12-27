# Grafito 0.56 - lote F / Nacar

Inspiracion macOS: [materiales e interfaz](https://developer.apple.com/design/human-interface-guidelines/materials). Tema oscuro satinado con reflejos estaticos, sin desenfoque por frame. Nacar es inicial sin preferencia; Fluent, Onix y Eclipse se conservan. Ventanas GTK con controles de cerrar, minimizar y maximizar a la izquierda; monitor y configuracion unificados. Dock Vulkan satinado conserva hitboxes y presupuesto; mate/reducido mantiene ruta ligera.

Controles abre panel nativo 480x760 a la derecha del monitor, singleton con reactivacion entre escritorios. Audio y avisos se consultan mediante helper PipeWire y makoctl en worker acotado, sin polling residente. Permite volumen 0-100 por aplicar; amplificacion explicita superior en ajustes; no inventa datos si servicio ausente. Accesos directos a Ajustes, Equipo y Juegos. Click de barra no se reenvia a clientes. Sin cambios a driver o servicios hasta que el usuario actua. Explorer y avisos reciben estilos separados, sin tocar Hyprland.

Evidencias: atlas GTK reales por socketpair, no KMS. Capturas Vulkan por software a 1920x1080 con wallpaper de laboratorio, panel sintetico separado. Pruebas 73 KMS, 10 Wayland, 1 Vulkan offscreen; sin XWayland compila. Aun pendiente QEMU del sistema instalado, GPU RTX 3060 y servicios fisicos. No se afirma bypass real, estabilidad de juegos, ni XDG popup externo resuelto.

ELF SHA256 1b0203a93145b59f80ce082bd4816a6aa1b55cd5772d6ae4630e83b50d5c4401.
Native tests 8b354e19a8f5e21f87d331baeb8194bf4802d5c1f0db616c85348d7af062569e.
Bundle f3a38165dd503423e1ab47faf54eeed708574040453d37f857542ce2454d7154.
116 fuentes verificadas; stage separado, no montaje ni instalacion A:.
