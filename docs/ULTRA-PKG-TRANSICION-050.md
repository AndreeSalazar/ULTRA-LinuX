# ULTRA PKG 0.5.0 — independencia por familias

27 dic 2026. El motor propio no llama a pacman. Inventario de 582 paquetes de una imagen verificada, no una lectura de la sesión física nueva. Transición reproducible, sin modificar la instalación.

| Candidato UPKG | Versión base | Versión propia | Consumidores candidatos por nombre |
|---|---|---|---:|
| bzip2 | 1.0.8-6 | 1.0.8-u2 | 9 |
| make | ausente | 4.4.1-u1 | 0 |
| lz4 | 1:1.10.0-2 | 1.10.0-u1 | 5 |
| xz | 5.8.4-1 | 5.8.5-u2 | 14 |
| zlib | 1:1.3.2-4 | 1.4-u1 | 45 |
| zstd | 1.5.7-3 | 1.5.7-u3 | 20 |

Frontera exacta prestada en este plan: glibc (385 consumidores candidatos), libgcc (124), libstdc++ (74), Bash (48). Son relaciones del inventario por nombre/proveedor, no una auditoría binaria ni clausura de todas las dependencias. No se declara independencia por tener seis candidatos.

Próxima prioridad: construir y verificar Bash upstream con la base prestada; después Binutils, GCC y runtimes, y glibc en una imagen separada. Comprobar ABI y consumidores antes de una sustitución real. El sistema activo sigue intacto. La última familia necesita transición explícita, no el plan de independencia estricta.

Seguridad: una generación firmada Ed25519 de laboratorio (3), metadatos fijados por SHA y seis UPKG (12.162.517 bytes). Rechazo de pin de clave/catálogo/snapshot incorrecto, rollback, raíz Arch, firma corrupta, paquete alterado. Se verifican bytes exactos firmados mediante copias temporales del índice, firma y clave pública. No existe aún una autoridad productiva de publicación o activación de paquetes. Los datos de laboratorio expiran el 2 de enero de 2027 UTC.

Pruebas: 30 Rust y Clippy; prueba positiva y 7 negativas en Windows y Linux QEMU, éxito de la entrada ultra paquetes y rechazo de componer por esa ruta. Binario musl compilado; no se instala. Ver evidencia JSON y scripts/probar_transicion_qemu.py.

El rendimiento de carga SSD es un frente separado: TUBO permanece experimental; comparar la misma partida y condiciones con descargas Steam pausadas. No hay nueva medición física que justifique cambiar la política de almacenamiento.
