# GRAFITO 0.57 · Configuración y juegos

La edición experimental parte de `49b0694`. Mantiene el compositor Wayland de GRAFITO con Vulkan y DRM/KMS. El menú E reserva el 9 para el canal experimental, el 1 para GRAFITO estable 0.50 y el 2 para el rescate Hyprland NVIDIA.

![Configuración en una sesión de prueba de GRAFITO](../evidencias/grafito-057/laboratorio/settings.png)

## Cómo jugar y registrar una incidencia

| Acción | Qué abre |
|---|---|
| Super + I → Gráficos y juegos | Biblioteca, monitor en vivo, diagnóstico e informe gráfico |
| Super + J | Juegos, con acceso a Steam y Heronite |
| Super + F10 | Monitor en vivo |
| Super + F11 | Inicio del diagnóstico de juego |
| Super + Shift + F11 | Marca de incidencia durante el registro |
| Super + Alt + F11 | Alternar pantalla completa |
| Super + Shift + A | Alternar efectos reducidos |
| Super + Shift + M | Volver al menú de ULTRA |

Para la primera prueba, mantener la preferencia de presentación actual. En Gráficos y juegos se puede elegir el arranque automático de XWayland y consultar el informe tras reiniciar la sesión. Los botones de diagnóstico solicitan acciones al compositor. La confirmación de envío solo acredita la entrega de la solicitud al socket.

Para comparar fluidez, repetir la misma escena tres veces durante 60 segundos con igual resolución, frecuencia, límite de FPS, VSync y versión de Proton. Anotar el modelo y el controlador, temperaturas, uso de CPU, GPU y VRAM y los tiempos de cuadro p95 y p99. Separar el 1 % bajo del juego de la frecuencia de los flips KMS. Marcar los tirones y comprobar Alt + Tab, audio, ratón relativo, retorno al escritorio y cierre de Steam. La prueba de suspensión y recuperación requiere el equipo físico.

## Cambios y contratos

- **H2 y H7 · DMG-05/07, SYNC-02/03.** Cada búfer de vértices mantiene su propio mapeo de memoria visible y coherente. Se actualiza después del retiro de su trabajo anterior. Si falla el mapeo por capacidad se conserva la ruta por rango. Al ocultar el cursor se retira su geometría y se ignoran cambios de posición para su dibujo hasta que vuelva a ser visible. Se conserva el movimiento relativo entregado al cliente.
- **H4 y H6 · SCH-08, INPUT-01/06.** El socket de acciones despierta la espera inactiva o la de DMA. La siguiente fase de preparación lee como máximo ocho datagramas por vuelta. El plazo de 40 ms sigue disponible para atender el seat. GTK y Wayland acuerdan 1024 × 744 para Configuración y 860 × 580 para Juegos. El foco y el cambio de escritorio siguen bajo la política del compositor.
- **H7 · UI-10.** Nácar usa una barra lateral con categorías, tarjetas agrupadas, muestras de tema y acento e ilustraciones originales. Brave usa la Tierra en el dock y el lanzador. El cambio de icono se limita a GRAFITO. Los controles respetan las preferencias de tema existentes.

## Comprobaciones

- [Pruebas locales de Rust](../evidencias/grafito-057/laboratorio/rust.txt) y [Python](../evidencias/grafito-057/laboratorio/python.txt). Pasaron 70 pruebas del núcleo, 39 del laboratorio Vulkan, 51 de Python y los controles adicionales de iconos y Steam. Linux GNU pasó la comprobación de tipos con y sin XWayland. Se conserva un aviso previo de API obsoleta en la captura del portapapeles.
- [ULTRA en QEMU](../evidencias/grafito-057/laboratorio/qemu.log). El ejecutable de Linux x86-64 se enlazó con las bibliotecas de la imagen 0.56. La inspección KMS detectó virtio_gpu. Pasaron 101 pruebas de KMS y 10 de Wayland. De las pruebas que requieren servicios adicionales se ejecutaron por separado 8 de integración y 3 de gestión de búferes. Incluyen clientes GTK y X11, pantalla completa, foco de Juegos, confinamiento del puntero y portapapeles. Permanecen seis pruebas especiales sin ejecutar, entre ellas la del cursor oculto con Vulkan por software. La máquina virtual solo tenía el controlador Vulkan de NVIDIA sin la tarjeta física.
- [Prueba Vulkan](../evidencias/grafito-057/laboratorio/stream.log) en la RTX 3060 de Windows. Una asignación para 25 cuadros del escritorio de laboratorio. Los bytes RGB de las cuatro posiciones coincidieron en seis repeticiones. [Captura Prisma](../evidencias/grafito-057/laboratorio/grafito.png) con datos simulados. Se incluye el coste de lectura de diagnóstico, ajeno a una partida normal.
- [SUPER GRAFO](../evidencias/grafito-057/laboratorio/super-grafo.json) registró 116 archivos indexados, 91 dependencias, cinco consumidores directos y cero ciclos detectados. Los 29 grupos de cinco planes siguen pendientes. Las 942 referencias sin destino local y las 22 alertas heurísticas de seguridad requieren revisión. El mapa de propiedad cubre 121 archivos sin duplicados.

La captura superior procede del cliente GTK compuesto en la prueba privada de GRAFITO. [Gráficos](../evidencias/grafito-057/laboratorio/graphics.png), [Apariencia](../evidencias/grafito-057/laboratorio/look.png), [Juegos](../evidencias/grafito-057/laboratorio/games.png) y [Aplicaciones](../evidencias/grafito-057/laboratorio/launcher.png) son capturas de GTK en Cage con Pixman dentro de QEMU. Los datos de pantalla son de la prueba.

## Instalación experimental en BMO-X2

El 27 de diciembre de 2026 se sustituyó la imagen PC de 0.56 por la [imagen verificada de 0.57](../evidencias/grafito-057/laboratorio/imagen.json), de 2 960 846 848 bytes. La lectura inicial de FAT32 indicó reparación pendiente. Antes de escribir, las comprobaciones posteriores devolvieron Healthy/OK y coincidieron las huellas de la imagen activa, su respaldo y el arranque. No se ejecutó una reparación del volumen.

El [paquete](../evidencias/grafito-057/laboratorio/menu-057.json) incluye cuatro archivos experimentales y el menú compartido. Durante la primera prueba el menú de 0.56 continuó esperando entrada tras una solicitud de apagado. Se incluyó la corrección que ya estaba en el repositorio. Las [pruebas de salida y empaquetado](../evidencias/grafito-057/laboratorio/report.txt) se repitieron sobre el árbol temporal y el EROFS resultante. La prueba del menú usa una versión ficticia 0.51. El [arranque de la imagen final](../evidencias/grafito-057/laboratorio/report-boot.txt) mostró 0.57, comprobó las cinco huellas y comparó 168 908 entradas sin cambios. La lista de excepciones comprende los cinco archivos y dos directorios del canal experimental.

El [instalador](../scripts/instalar_e_dual_057.py) se limita a esta actualización desde 0.56 y requiere la candidata local exacta. El [registro posterior](../evidencias/grafito-057/laboratorio/installation.json) incluye las huellas de EFI, datos, imagen genérica, respaldo estable y daily.sh. Se conservó el respaldo de la imagen anterior en `build/ultra-e-menu-20261227-045233/sistema-pc.erofs`. Para recuperación inmediata, iniciar la opción 1 o la 2 del menú E. Si fuese necesario restaurar la imagen completa, verificar antes el SHA de la copia de 0.56 contra el campo `base` del manifiesto.

El arranque en la RTX física, una partida real de Steam/Proton y la recuperación por suspensión siguen pendientes. El canal estable y los valores predeterminados de sincronización se conservan.
