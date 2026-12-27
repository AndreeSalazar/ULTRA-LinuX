# ULTRA Readline 8.3.6-u1

Fuente GNU 8.3 y seis parches con 7 firmas verificadas del mantenedor (https://tiswww.case.edu/php/chet/readline/rltop.html). El paquete fuente se identifica por digest del manifiesto canónico de fuentes firmadas.

Primera construcción rechazada: aunque estaban presentes los 860 símbolos exportados de ambas bibliotecas, faltaba resolver el símbolo de terminal UP en despliegue. Corrección explícita SHLIB_LIBS=-lncursesw; sonames libreadline.so.8 y libhistory.so.8, 778/778 y 82/82 símbolos antiguos conservados, cero faltantes. Verificación de biblioteca cargada realmente desde staging; no solo nombre del archivo. No es auditoría ABI total.

54 entradas; cubre 46/46 rutas originales usr, conserva /etc/inputrc fuera del paquete. UPKG de 2.999.507 bytes, SHA e84864f7d87641c94f74bca51725d25891df16c767ba11aee03f48cbb7348d0a. Generación 6 del índice firmado de laboratorio: nueve candidatos. Catálogo de familia terminal aislado: Bash y Readline candidatos, glibc y ncurses exactos prestados.

Composición desde UPKG firmados en una carpeta nueva (222 entradas); PTY real con escritura visible, corrección mediante retroceso y repetición por historial. Las sumas SHA de /etc/inputrc, Bash original y las dos bibliotecas originales permanecieron intactas en QEMU. No se instaló en ULTRA ni se validó en hardware físico.

Siguiente: ncurses 6.6 (biblioteca, terminfo y ABI), luego Binutils y runtimes del compilador; glibc se deja para una imagen separada y auditoría de consumidores. No cambiar la base activa hasta tener mecanismo transaccional y recuperación probados.
