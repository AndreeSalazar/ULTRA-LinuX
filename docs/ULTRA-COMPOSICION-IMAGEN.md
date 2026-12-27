# Composición de la imagen ULTRA instalada (2026-12-27)

Medición en QEMU de la copia local EROFS idéntica a la instalación de 12:27 Lima (SHA-256 3b2d90ea6e203f072ea26c2813814c91c278986f535329de26988cce48b0196d), montada como dispositivo secundario **solo lectura**. No se accedió a disco físico, datos personales ni EFI. 2.960.867.328 bytes comprimidos; 5.481.058.848 bytes lógicos de 105.590 archivos regulares únicos (hardlinks deduplicados); 55.386 enlaces simbólicos aparte. Se examinaron los 582 manifiestos de la base pacman (3 vacíos).

- Arch: propiedad por rutas de manifiestos 83,377%; metadatos de su base 0,497%; juntos 83,874% en bytes lógicos.
- Espacios de nombres ULTRA: 101.067.080 bytes, 267 archivos, 1,844%; incluye ejecutables y scripts ultra/grafito/bmo, recursos y configuración de integración, no prueba autoría exclusiva.
- Otros programas fuera de base o sin clasificar: 10,822%.
- Kernel/módulos/firmware fuera de manifiestos: 0,742%.
- Otros archivos sin clasificar: 2,718%.

La propiedad por ruta en la base de paquetes no certifica que los bytes no se hayan modificado. Los archivos fuera del manifiesto no son automáticamente código propio. Algunos componentes en espacios ULTRA tienen recursos externos (p. ej. fuentes). Esto no cuenta líneas de código, responsabilidades, porcentaje de independencia ni tamaño comprimido por clase. Es una medida de huella lógica reproducible, no de mérito de ingeniería. El conteo de candidatos firmados de sustitución (zlib, bzip2, lz4, xz, zstd, bash, readline) es 7 de 582 = 1,20%, separados de los nueve complementos nuevos; no desplegados en la imagen medida.

Scripts auditar_propiedad_imagen.py y auditar_propiedad_imagen_qemu.py; JSON de resultados en evidencias/ultra-propiedad-imagen-20261227.
