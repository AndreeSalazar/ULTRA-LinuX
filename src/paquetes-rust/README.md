# ULTRA PKG 0.1.0 (experimental)

Motor Rust std-only sin dependencias externas y sin unsafe. No llama a pacman, no descarga, no instala ni extrae paquetes. No modifica ULTRA en ejecución.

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
