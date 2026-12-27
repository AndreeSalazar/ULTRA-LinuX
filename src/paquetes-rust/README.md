# ULTRA PKG 0.5.1 (experimental)

Motor Rust con SHA-256 de sha2, sin unsafe en el código ULTRA. No llama a pacman ni modifica el sistema activo. El staging únicamente crea un directorio nuevo.

## Uso desde el taller

```sh
cargo run --manifest-path src/paquetes-rust/Cargo.toml -- auditar evidencias/main-integrado/2026-10-25/sistema-paquetes.txt src/paquetes-rust/direct-pc.txt
cargo run --manifest-path src/paquetes-rust/Cargo.toml -- buscar evidencias/main-integrado/2026-10-25/sistema-paquetes.txt vulkan
cargo run --manifest-path src/paquetes-rust/Cargo.toml -- plan src/paquetes-rust/tests/fixtures/dry-run.tsv demo
```

El catálogo TSV v1 utiliza ocho columnas: nombre, versión, origen (ultra/upstream/arch/unknown), URL HTTPS declarada, SHA-256 declarado, licencia, dependencias exactas name=version separadas por coma y conflictos por nombre; '-' significa lista vacía. Una sola versión por nombre; no implementa todavía comparaciones de versiones Arch, proveedores virtuales, alternativas ni firmas. Los hashes no se verifican contra artefactos aún. Las pruebas usan datos sintéticos, no URLs de descargas reales.

El plan es determinista, rechaza ciclos, conflictos, versiones inconsistentes, dependencias ausentes y procedencias Arch/unknown. Un plan válido no garantiza que sus paquetes estén construidos, firmados o sean compatibles. Los fallos no producen planes parciales. Los límites de tamaño y profundidad evitan entradas ilimitadas.

El manifiesto histórico contiene 562 paquetes. El snapshot direct-pc contiene los 100 nombres de la receta PC actual; 86 coinciden, 14 no aparecen en el manifiesto antiguo, y 476 entradas históricas no están en la lista directa. Esta comparación NO mide la imagen instalada de diciembre ni permite eliminar automáticamente las 476 entradas.

Próximos contratos: importar inventario con dependencias reales, validar procedencia upstream y recetas, construir en sandbox, verificar hashes/firma y producir imagen EROFS nueva. No ejecutar cambios de administración hasta implementar transacciones y rollback.

## Importación 0.2.0 (solo lectura)

```sh
ultra-pkg importar-db DESC_DIR
```

Lee archivos `.desc` regulares de un directorio de metadatos plano y acotado, preserva dependencias, restricciones, opcionales, proveedores, conflictos, reemplazos, licencia, URL declarada y tamaño cuando existe. Candidatos por nombre **no** equivalen a resolución de versiones; no se habilita instalación. La captura real del 26 de diciembre usa los dos scripts del taller `inventario_ultra_qemu.py` y `preparar_desc_ultra.py`. Evidencia: 582 registros, 2.852 dependencias obligatorias, 430 con proveedor por nombre y cero nombres sin candidato. 20 pruebas Rust y Clippy sin advertencias.

## Versión 0.3.0

```sh
ultra-pkg verificar-fuente fuente.tar.gz SHA256
ultra-pkg verificar-paquete archivo.upkg
ultra-pkg preparar archivo.upkg NUEVO_DIRECTORIO SHA256
```

`preparar` existe solo en Linux. Exige SHA completo proporcionado por un catálogo previamente autenticado, no escribe sobre directorios existentes, no activa el sistema y deja una marca de completitud al final. Un fallo de E/S puede dejar staging incompleto, nunca autoriza instalación. No ofrece garantía de apagón ni transacción A/B todavía. Se utiliza la biblioteca Rust sha2 0.10.9 fijada en Cargo.lock en lugar de implementar criptografía propia; el código ULTRA mantiene forbid(unsafe_code). Python se usa para coordinación QEMU, transformación de TAR sin extraer y OpenSSL Ed25519 en el índice.

Primer UPKG: bzip2 1.0.8-u1 generado desde la fuente oficial, 21 entradas, dos construcciones idénticas. `scripts/construir_upstream_qemu.py`, `scripts/empaquetar_ultra.py`, `scripts/verificar_indice_ultra.py` y `scripts/probar_staging_upkg_qemu.py` documentan y prueban el piloto. No sustituye aún la base de Arch.

## 0.4.0: composición de paquetes

```sh
ultra-pkg componer NUEVO_DIR PAQUETE1 SHA256 PAQUETE2 SHA256
```

Valida toda la familia antes de crear staging: arquitectura homogénea, nombres únicos, ausencia de choques entre rutas/ancestros, hashes de paquete y archivo; mantiene como máximo un payload en memoria por verificación/escritura. La autenticidad de los SHA viene de un índice previamente verificado. El marcador solo se escribe al finalizar; no hay activación, rollback duradero ni instalación sobre raíz activa. La familia real Make/zlib/bzip2 pasó QEMU con 43 entradas y validaciones funcionales. Clippy limpio en Windows y Linux.


## 0.5.0: transición autenticada, sin activación

- Nuevo plan de transición determinista a partir del snapshot real de 582 paquetes.
- El plan estrictamente independiente sigue rechazando paquetes Arch y desconocidos.
- La transición admite únicamente dependencias Arch exactas presentes en el snapshot y las identifica como frontera prestada. No acepta Arch como raíz nativa ni permite conflictos con paquetes instalados.
- El coordinador de laboratorio verifica firma Ed25519, generación, expiración, pines del catálogo/snapshot, identidad y SHA completo de cada UPKG, además del contenido interno mediante Rust. Nunca instala.
- Entrada de sistema futura: ultra paquetes --version / ultra paquetes transicion CATALOGO SNAPSHOT_TSV RAICES. La ruta está limitada a lectura y planificación; sin activar ni componer por esa interfaz.

Resultado real: seis artefactos nativos autenticados (cinco sustituciones y una adición); cuatro dependencias exactas prestadas. 30 pruebas Cargo, Clippy limpio, 1 caso firmado positivo y 7 negativos tanto Windows como Linux QEMU.

0.5.1: los modificadores de locale POSIX (por ejemplo en@quot) están permitidos como componentes de ruta ASCII; las prohibiciones de rutas absolutas, .., symlinks externos y tipos especiales siguen intactas.
