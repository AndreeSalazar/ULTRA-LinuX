# Menú E: Estable y Experimental (2026-12-26)

Opción 1: Grafito Estable 0.50, por defecto. Opción 9: Grafito Experimental 0.51.
Las opciones 2–8 conservan Hyprland, Cage, diagnósticos y recuperación.
El canal experimental tiene un ejecutable, supervisor y activos propios en
/usr/local/libexec/grafito-experimental; el lanzador requiere UID 0 y consola
en stdin, no admite argumentos o rutas externas y no acepta enlaces simbólicos.
Un fallo devuelve al selector, nunca reemplaza la sesión estable.

El QEMU aislado arrancó la imagen dual, verificó ambos hashes ELF, ejecutó
el ensayo de terminal PTY (9, flechas, retorno, ausencia, argumentos/enlaces
rechazados) y comparó 168881 entradas no modificadas, 5476548350 bytes de
archivos regulares. Se añadieron solo los 11 archivos del nuevo menú y bundle
más dos directorios de experimental. EROFS 2960388096 bytes SHA-256
a52ead6585a0dfec5fb0ae2a9ad76ed11b700a8ee06cfedfb95d7ceb2d6ee8d9.

Instalación autorizada con respaldo en A y C y SHA verificadas. EFI, datos,
imagen genérica y daily.sh 0.50 comprobados sin cambios. Esta validación
es QEMU y verificación de instalación; falta arranque y prueba física
del canal Experimental. La imagen estable 0.50 original puede restaurarse
desde los respaldos mediante el flujo de recuperación autorizado.
Ver evidencias/grafito-menu-dual-2026-12-26/.
