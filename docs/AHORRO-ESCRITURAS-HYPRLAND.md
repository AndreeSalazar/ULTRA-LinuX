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

## Segunda ronda: persistencia única y arranque sin duplicar entrada

Commit posterior a la primera candidata ba0d1b3:
- ultra_persistencia.py comparte comparación exacta de bytes, archivo regular
  propio, permiso, identidad y mtime, no-follow/no-block y validación de ruta.
  La escritura modificada utiliza temporal, fsync y reemplazo atómico;
  una coincidencia no hace ni fsync ni rename. Un fallo mantiene el anterior.
  Se instala solo en /usr/local/libexec en los constructores principales.
- ultra-sonido: evita reescribir PW_CONF y estados/volumen iguales. Ya
  comprobaba los controles PipeWire antes de set-param, no se sacrifica esa
  lectura ni se altera límite de volumen, ecualizador o grafo.
- ultra-pantallas: si old/new son exactamente iguales y el monitor confirma
  el ajuste, persiste solo si hace falta sin iniciar el vigilante de rollback,
  reconfigurar ni pedir confirmación. Los cambios reales conservan rollback.
- ultra-entrada: guardar configuración idéntica conserva el archivo; el
  arranque distingue restaurar-inicio y un comprobante efímero de la misma
  instancia Hyprland emitido SOLO tras restauración exitosa. La recarga real
  y la acción manual restaurar conservan la validación por dispositivo.
  No se omite una restauración por coincidencia de configuración global,
  porque eso no demuestra las opciones de cada ratón.
- ultra-bibliotecas: catálogo/selecciones metadatos JSON y VDF se reemplazan
  solo si cambian. Registrar Steam ya preservaba VDF si no había cambios;
  se evita escribir de nuevo el respaldo idéntico y no se tocan partidas,
  prefijos ni archivos del juego. No elimina bibliotecas indisponibles.

Pruebas ejecutadas como UID 1000 en QEMU Linux aislado con el kernel PC y
base previa 0.57: 7 persistencia (incluido recibo de inicio, fallo, enlace,
FIFO, modo y no fsync/rename idéntico), 8 sonido, 8 entrada, 6 pantallas
(incluido watchdog real tras matar proceso de laboratorio), 18 validación
bibliotecas y 7 registro Steam = 54 comprobaciones aprobadas.
Log: build/persistencia-qemu-20261227-121449/serial.log.
No se prueban hardware, Steam autenticado, disco físico ni la carga real.

Guardar energía al iniciar ya usa guardar=False, solo escribe runtime.
Los eventos de kernel persistentes se acotan/rotan y son evidencia importante;
se dejan intactos. El registro global de sesión usa /run; no se interpreta
como escritura continua al SSD. Siguiente: medir la frecuencia real de
escritura con I/O por proceso y tiempos de arranque en el PC, no eliminar
servicios útiles de forma genérica. A: permanece intacta.
