# Mapa de ULTRA-LinuX (SUPER GRAFO)

> Generado por SUPER GRAFO el 2026-12-26, en el commit e0618f6 (Grafito 0.48: regresión Linux y perfil Obsidiana reversible). Lo rehace «Save para SUPER GRAFO» (o `--consulta guardar`).
> **Para retomar:** leer este mapa primero; para el detalle, preguntar a SUPER GRAFO (MCP: `resumen`, `archivo`, `tiempo`, `vivo`...) solo lo que haga falta.

## Resumen

- 6 crates en 3 capas (por sus dependencias de `Cargo.toml`), 19725 lineas de Rust.
- 3019 archivos indexados, 157 dependencias entre archivos, 0 ciclos.
- Sospechas del museo: 10 de Seguridad, 0 de Rendimiento, 163 de Elegancia.
- Marcados por SARIF o la terminal: 0 archivos.

## Capas, de la base a la cima

En el grafo, cada capa es una columna (la 0 a la izquierda).

| Capa | Crate | Que es | Archivos | Lineas | Usa | Marcados |
|---|---|---|---|---|---|---|
| 0 | `ultra-compositor-core` |  | 11 | 2667 |  | 0 |
| 0 | `ultra-pkg` |  | 5 | 1241 |  | 0 |
| 1 | `ultra-compositor-render` |  | 3 | 391 | ultra-compositor-core | 0 |
| 1 | `grafito-vulkan-lab` |  | 12 | 5585 | ultra-compositor-core | 0 |
| 1 | `grafito-wayland-lab` |  | 8 | 3671 | ultra-compositor-core | 0 |
| 2 | `grafito-kms-lab` |  | 16 | 6170 | grafito-wayland-lab, ultra-compositor-core | 0 |

## Lo mas grande (lineas de Rust)

| Archivo | Lineas |
|---|---|
| `src/compositor-rust/kms-lab/src/vulkan_bridge.rs` | 2080 |
| `src/compositor-rust/wayland-lab/src/lib.rs` | 1497 |
| `src/compositor-rust/src/lib.rs` | 1228 |
| `src/compositor-rust/vulkan-lab/src/shell_scene.rs` | 1160 |
| `src/compositor-rust/vulkan-lab/src/desktop_scene.rs` | 998 |
| `src/compositor-rust/vulkan-lab/src/main.rs` | 978 |
| `src/compositor-rust/vulkan-lab/src/shell_state.rs` | 825 |
| `src/compositor-rust/kms-lab/src/main.rs` | 754 |
| `src/compositor-rust/wayland-lab/src/native.rs` | 578 |
| `src/compositor-rust/wayland-lab/src/close_worker.rs` | 510 |

## Lo mas tocado (commits que lo cambiaron)

| Archivo | Cambios |
|---|---|
| `src/compositor-rust/kms-lab/src/main.rs` | 16 |
| `src/compositor-rust/vulkan-lab/src/main.rs` | 14 |
| `src/compositor-rust/wayland-lab/src/main.rs` | 14 |
| `src/compositor-rust/kms-lab/src/vulkan_bridge.rs` | 13 |
| `src/compositor-rust/vulkan-lab/src/desktop_scene.rs` | 12 |
| `src/compositor-rust/vulkan-lab/src/shell_scene.rs` | 11 |
| `src/compositor-rust/src/lib.rs` | 10 |
| `src/compositor-rust/vulkan-lab/src/options.rs` | 10 |
| `src/compositor-rust/wayland-lab/src/native.rs` | 9 |
| `src/compositor-rust/kms-lab/src/native_app.rs` | 8 |

## Historia

316 commits, del 2026-10-18 al 2026-12-26. De 7 a 3017 archivos y de 466 a 814283 lineas (segun git).

## Como seguir

- Ver el grafo organizado: abrir esta carpeta en SUPER GRAFO, vista Grafo (el orden esta en `super-grafo/orden.json`).
- La Ciudad en el tiempo: `--tiempo`; en vivo: `--vivo` con el programa escribiendo `.super-grafo-vivo.jsonl`.
- Rehacer este mapa: «Save para SUPER GRAFO» o `ultra-carpetas --consulta guardar <carpeta>`.
