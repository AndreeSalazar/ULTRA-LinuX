# ULTRA: escritura por cambio, no por repetición

27 dic 2026. Grafito congelado; Hyprland 0.57 como escritorio diario.

## Hallazgo y cambio

ultra-personalizar reescribía personal.json, los seis archivos de tema
(waybar.css/jsonc, mako.conf, fuzzel.ini, los dos eww), también terminal
y algunas rutas runtime cuando se invocaba, aunque coincidieran los bytes.
Además aplicar reiniciaba swaybg, Waybar, Mako y tarjetas independientemente
del ajuste. El fondo SVG/PNG ya tenía un hash para no volver a rasterizar
y mantenía una sola copia; se conserva.

- escribir compara bytes de archivo regular, propietario correcto y modo
  0600, mediante FD no-follow; no sigue enlaces, no abre FIFOs de forma
  bloqueante; verifica identidad y devuelve sin reemplazar al ser idéntico.
  Un cambio real conserva el reemplazo atómico. No borra cachés ni historial.
- generar informa únicamente de archivos realmente modificados.
- aplicar compara claves y recarga consumidores afectados: reloj/barra a
  Waybar, avisos a Mako, cursor a GTK/Hyprland, fondo solo tras cambio de
  fondo/imagen/acento, tarjetas si corresponde. Repetir elección no reinicia
  los servicios. ultra-personalizar reaplicar mantiene recuperación explícita.
- Las nuevas decoraciones convierten el foco activo en dorado; no se cambia
  el motor de Hyprland ni el compositor experimental Grafito.

## Verificación

scripts/probar_escritura_config.py: Linux QEMU 4/4 (mismo inode y mtime,
cambio real, rechazo symlink, persistencia idéntica, prueba del tema real
y selección reloj/avisos/cursor con llamadas simuladas, reaplicar).
scripts/probar_onix_hyprland.py: 5/5 en Windows con UTF-8.
La verificación de aspecto y latencias reales aún requiere metal.

## Siguiente revisión

Otras escrituras con reemplazo: ultra-sonido preparar genera PW_CONF en
cada sesión, guardar volumen/perfiles hace fsync; ultra-entrada solo guarda
explícitamente, restaurar no persiste; ultra-pantallas, ultra-hud y
ultra-bibliotecas requieren medir sus entradas y frecuencia. No eliminar
logs de seguridad, respaldos ni shadercache; monitor principal de sesión
escribe a /run y exporta al final (no confundir con escritura continua en SSD).
ultra-espacio ya limita limpieza a registros cerrados, antiguos y grandes.
Un solo archivo válido por familia, cambios persistentes atómicos y
diagnósticos acotados; no trasladar indiscriminadamente AppData de Windows.
