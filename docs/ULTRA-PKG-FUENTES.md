# ULTRA PKG: fuentes y emojis (2026-12-27)

Cinco paquetes de datos independientes de la distribución, arquitectura any, 17.689.000 bytes UPKG (16,87 MiB), 18 archivos incluidos: ocho fuentes, cinco licencias OFL 1.1 y cinco manifiestos de procedencia.

- ultra-emoji: Noto Color Emoji v2.051, CBDT/CBLC, banderas y secuencias GSUB.
- ultra-symbols: Noto Sans Symbols 2, símbolos matemáticos, pictogramas y Braille.
- ultra-terminal-font: JetBrains Mono regular/cursiva variable.
- ultra-office-fonts: Arimo regular/cursiva variable, alternativa de métricas compatibles con Arial.
- ultra-text-fonts: Noto Serif regular/cursiva variable.

No se redistribuyen fuentes propietarias de Windows. Se conservan Adwaita, DejaVu, Papirus, Font Awesome y las fuentes de identidad propias. Los 13 blobs de fuentes/licencias se obtienen de las revisiones fijas de repositorios oficiales: se valida su identificador Git y se registra SHA-256 individual. Esto no equivale a una firma criptográfica del mantenedor. El índice local Ed25519 de generación 7 conserva los nueve paquetes previos, añade cinco, no prolonga caducidad.

## Verificación

El empaquetador Rust validó los 14 artefactos. QEMU sin red ni discos físicos: índice firmado verificado en Linux y composición de los cinco paquetes any en directorio nuevo, no root. FontTools analizó las ocho fuentes; se comprobaron puntos de código de español, euro, Braille, emoji y banderas, y tablas de color y secuencias de Noto Emoji. Fontconfig eligió las cinco familias esperadas y sus archivos de staging. No se ha validado todavía cada secuencia ni la visualización de Brave o aplicaciones sobre el equipo físico.

## Uso y límites

Generar los cinco tar y UPKG con scripts/obtener_fuentes_ultra.py DIRECTORIO_NUEVO. Se debe fusionar el índice de fuentes con el índice anterior previamente verificado, preservar los artefactos y firmar el resultado con la clave de laboratorio protegida. El verificador de índice exige pin y generación. No mezclar arquitecturas any y x86_64 en una misma operación de composición según el contrato actual. La integración de las fuentes en la próxima imagen y la prueba gráfica del selector Super+Punto en Hyprland son pasos separados. No se ha modificado A:, ni GRAFITO congelado, ni instalado fuentes en Windows.
