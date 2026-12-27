# ULTRA de uso diario: referencia Ubuntu 26.04 LTS

Fecha: 27 diciembre de 2026. Auditoría por función, no por coincidencia literal de nombres. Referencias oficiales: [ubuntu-desktop-minimal](https://packages.ubuntu.com/en/resolute/amd64/ubuntu-desktop-minimal), [ubuntu-desktop](https://packages.ubuntu.com/en/resolute-updates/amd64/ubuntu-desktop), [notas de Ubuntu 26.04 LTS](https://documentation.ubuntu.com/release-notes/26.04/summary-for-lts-users/).

Ubuntu integra herramientas de escritorio, navegador, archivos, documentos, fuentes, compresión, calculadora, imágenes, audio, red, discos, respaldo, impresoras, Bluetooth, calendario, idiomas y actualización. ULTRA debe cubrir funciones, no copiar GNOME, APT, Snap ni demonios innecesarios. La matriz config/perfiles-uso-diario.tsv registra 30 áreas y separa base, gaming, oficina, periféricos e idiomas. scripts/auditar_uso_diario.py verifica el SHA del inventario de 582 paquetes, distingue presencia en snapshot, fuente local y candidato de índice (la mera presencia en índice no valida firma ni instalación). El snapshot no equivale a la imagen física actual.

## Resultado comprobado: dos candidatos nuevos

- 7zip 26.06-u1: 3.129.108 bytes, 71 entradas; binario Linux x64 del mantenedor, no construido desde fuente. SHA-256 del binario comprimido y del código fuente cotejados con [publicación oficial de 7-Zip](https://github.com/ip7z/7zip/releases/tag/26.06). Se preservó el código fuente en el taller y licencia LGPL/BSD con restricción unRAR. El binario 7zzs redundante no se incluye; no se añaden alias falsos zip/unzip. ABI real libpthread.so.0, libstdc++.so.6, libgcc_s.so.1, libc.so.6. Pruebas ZIP/7z/TAR con Unicode y 1 MiB de datos, integridad, archivo truncado rechazado, preservación de archivo existente y fixture de rutas relativas/absolutas. El fixture no constituye auditoría general de archivos hostiles.
- bc 1.08.2-u1: 629.144 bytes, 7 entradas; bc/dc compilados desde código fuente de GNU, firma verificada con el llavero GNU (Ken Pizzini, huella 325B54E4653F935A25CF32BDA186278D426A38E9, confianza Web-of-trust no configurada). Make de ULTRA. No Flex/Texinfo añadidos: analizadores y manuales generados en fuente firmada; SHA de manuales conservado. Sin readline en esta configuración. make check terminó correctamente (varios subdirectorios sin pruebas declaradas, no presumir suite exhaustiva). Siete oráculos de precisión decimal, raíz, base hexadecimal y números grandes; libc.so.6 es la dependencia indicada por readelf.
- 16 UPKG en índice de generación 8, firma local Ed25519, sin prolongar caducidad. Los dos paquetes nuevos juntos pesan 3.758.252 bytes (~3,58 MiB). QEMU sin red/discos físicos, composición nueva no root de los dos, 78 entradas, pruebas reales exitosas. No se instaló nada en A: ni cambió Grafito.

## Siguientes funciones de mayor valor

1. Gestor de archivos comprimidos con selección y extracción en carpeta nueva, límites de tamaño/entradas, rechazo de traversal, enlaces y rutas peligrosas. No hacer una GUI que invoque 7zz sobre archivos arbitrarios sin aislamiento.
2. Calculadora visual ligera usando bc/dc con entradas acotadas y sin eval de shell.
3. Visor local de PDF, visor multimedia y documentos (LibreOffice como perfil opcional, no todos los paquetes de GNOME).
4. Montaje USB/MTP/SMB, Wi-Fi y Bluetooth, CUPS y escáner solo con hardware y perfil necesario.
5. Fonts/emoji, selector y aplicaciones ya validados quedan pendientes de componer en la próxima imagen de prueba; carga SSD requiere prueba física separada.
