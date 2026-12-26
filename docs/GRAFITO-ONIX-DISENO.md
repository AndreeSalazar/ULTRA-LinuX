# Grafito Ónix — dirección visual (propuesta posterior a 0.53)

Referencias consultadas:
- [Apple HIG: Materials](https://developer.apple.com/design/human-interface-guidelines/materials): jerarquía mediante materiales, legibilidad, modo de contraste y transparencia reducida.
- [Apple HIG: Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars): navegación flotante y compacta cuando disminuye el espacio.
- [macOS Tahoe 26](https://www.apple.com/newsroom/2025/06/macos-tahoe-26-makes-the-mac-more-capable-productive-and-intelligent-than-ever/): centro de control personalizable, navegación de cristal, barra transparente, overlays para juego.

## Identidad propia

Grafito Ónix: negro carbón #0a0d15, grafito #151c2a, cian #76e2ea, violeta #8f79d4. Radios con dos escalas, 12 para controles / 22 para módulos. Un único acento brillante por sección; detalles de gradientes suaves y brillo especular en superficies flotantes. Legibilidad antes que transparencia: paneles y datos densos semiópacos, no vidrio sobre texto crítico. Iconos propios, no recursos Apple.

Pantalla: una tarjeta hero con monitor en miniatura generado a partir del modo real, frecuencia física y controles segmentados; tarjeta técnica con rutas Vulkan/XWayland y estado real. Audio: canales visuales asimétricos, maestro + apps activas y EQ; no barras que simulen niveles si no hay mediciones. Notificaciones: tarjetas flotantes sobre ventanas con contraste, no mostrar contenido privado adicional. Apariencia: miniaturas de fondos reales y acentos. Ratón: área de prueba local de sensibilidad. Atajos: catálogo por categoría con asignaciones reales.

## Presupuesto de rendimiento

No desenfocar el escritorio completo en cada flip. Reusar texturas y geometría; blur/reflejo solo en región flotante visible cuando el fondo cambia, modo mate y movimiento reducido. En juego fullscreen opaco, el fondo debe seguir omitido. Validar equivalencia de píxeles en Vulkan, 74.973 Hz físico, tiempos p95/p99 y consumo comparable. La versión 0.53 funcional no se modifica por una exploración estética.
