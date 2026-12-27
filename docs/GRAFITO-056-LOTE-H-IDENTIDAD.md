# Grafito 0.56 - lote H / Identidad del escritorio

Barra superior Vulkan de una sola superficie opaca, separadores discretos, reloj y espacios claros; solo seleccion/hover resaltado. Dock satinado con esmalte sobrio y estado/indicador original. Material mate y modo reducido preservados; ninguna ruta de blur de fondo ni daemon nuevo. Hitboxes y articulacion de paneles no cambian. Marcos de clientes negociados: degradado opaco acotado al titulo, contorno y tres botones derechos, se conservan los 36px fisicos y cuerpo del cliente sin pintar.

Aplicaciones, Juegos, Escritorios y Emoji con cabecera horizontal y estilo Nacar coherente. Iconos SVG originales diferenciados para herramientas, iconos reales cuando existen; nueve espacios visibles en 780x550, atajos. Busqueda real por alias de etiqueta, terminos y acentos; oculta grupos sin resultados y Enter solo abre coincidencia unica. Equipo adopta tarjetas compactas del estilo de Ajustes. Mantiene las preferencias anteriores, no ejecuta Steam durante pruebas.

Evidencia: 6 vistas GTK cliente SHM real (lanzador, juegos, escritorios, monitor, emoji y busqueda Steam) por socketpair. Render Vulkan offscreen por software 1920x1080, escritorio y panel LAB; no KMS/RTX. Se prueba que el fondo alternativo no cubre la barra opaca comparando pixel anterior, 100 rondas ocultas sin upload, dano SHM parcial y recorte exactos. 74 testes KMS, 10 Wayland, 1 Vulkan real software; check sin XWayland. Test de marco real a distintas resoluciones comprueba que no invade cuerpo cliente. 43 testes Python locales y 116 fuentes verificadas. No se declara bypass o estabilidad fisica, popup externo sigue pendiente.

ELF SHA256 fef33b50913151bf2a52c4b2675981849a78ed088151d3d672bc0c5ee628d491.
Native tests 716c1a7a7dc50022d8cd610b117f787f98c67fa16d168962771ee03f108fc921.
Bundle 436c22f5b6a858ab58686333b76dfb1b5e45c93f0e6623ece06c7eedf45b2062.
23 activos stage; no montaje ni instalacion en A:.
