# ULTRA / Grafito 0.56 · análisis de prueba física y apagado

27 diciembre 2026, observación de Eddi: 0.56 funciona, aún requiere mejoras.

## Evidencia física disponible
- A: registra el último arranque 05:30:44; 5 módulos, lectura 862 us, carga 1,966,011 us, total 1,966,873 us, 2.88 s de uptime al hardware. No es tiempo hasta escritorio ni medida FPS. Últimas mediciones típicamente 1.96–2.04 s, con un arranque previo de 6.51 s.
- Último dmesg es de arranque y no de juego: driver NVIDIA 615.78.08, PCI 10de:2504, DRM inicializado a ~3.20 s; advertencia parámetro fbdev desconocido y EDID pixel clock. Sin eventos OOM, Xid GPU o throttling observados en esa captura de arranque, no certifica estabilidad durante el juego.
- FAT-fs informa volumen desmontado incorrectamente. Windows Warning / Full Repair Needed; CHKDSK sin /F ni cambios no encontró errores de archivos/carpetas. No reparar sin respaldo y confirmación, no escribir nueva imagen sobre unidad advertida. No se deduce daño físico.
- No hay informe de sesión Grafito 0.56 posterior a la prueba: menú exporta sólo al terminar launcher exterior, que normalmente requiere salir de Grafito y luego Q. Los datos de latencia guardados en HOME no están disponibles en A:; no se presupone que el usuario los generó.

## Cambios locales
- Init PID1: espera cooperativa hasta 4 s y espera hasta 2 s para recoger procesos tras SIGKILL si fuera imprescindible; sin espera fija de 1 s, sin bucle infinito, sin saltar sync/desmontaje. EBUSY de umount se reintenta 5 veces con pausas de 100 ms, conserva remount sólo lectura si persiste. No lazy detach de los targets de datos.
- Nuevo src/apagado.c: al apagar, antes de soltar /arch, snapshot de últimos 256 KiB del log de cada canal, máximo 128 líneas completas y <=1024 bytes por registro, lista explícita de prefijos/ASCII, rechazo de enlace/propietario no válido y texto arbitrario. Publicación con archivo temporal exclusivo, fsync y rename, conserva anterior si no hay métricas. No copiar entrada de teclado, rutas o logs arbitrarios ni trabajo residente. Archivo grafito-experimental-ultimo.txt / grafito-estable-ultimo.txt; no afirma que todos los procesos hayan finalizado. dmesg-final separado conserva registro del kernel de fin de sesión.
- Menú respeta marker de energía para Grafito igual que Hyprland. Wrapper conserva el informe previo y copia variante por canal validado.

## Verificación
GCC 14.2 Debian del laboratorio: gate de guardianes para módulo, init, hardware y particiones; link de init static-pie completo con banderas hardened/UB de producción; NO se ejecutó como PID1. Fixture de hijos privados (reap, timeout y terminación de hijo de prueba) y métricas (líneas incompletas/symlink/propietario/texto inválido, preservación informe, límite 128). PTY real del menú en user namespace UID0, cinco rutas anteriores más power exit estable y experimental, sin apagar host. Exportación de canales con montaje ficticio (sin montar disco). No es una prueba de apagado físico ni prueba de FAT32 bajo nuevo init. Pendiente reconstrucción initramfs/kernel, QEMU con disco desechable y confirmación de instalación; A: conserva 0.56.
