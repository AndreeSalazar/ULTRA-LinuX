# ULTRA TERMINAL.RS

**Estado actual:** Foot retirado a petición de Eddi. Las referencias a
Foot como rescate más abajo corresponden a la primera candidata no instalada.

El terminal interactivo de ULTRA cambia de Foot (C) a Alacritty (Rust),
con un lanzador propio escrito en Rust estándar. No se reimplementa el
emulador VT ni se afirma que todas las bibliotecas de gráficos y fuentes
sean Rust. Alacritty usa Wayland; el paquete oficial de Arch 2026/11/04
verificado por SHA-256 del índice fue alacritty 0.17.0 (94e7c887).

- `src/rootfs/terminal-rust/main.rs`: argumentos tipados, sin expansión
  por shell ni unsafe, exec nativo. Conserva los argumentos del proceso;
  si falla exec del motor, Foot es el rescate; no relanza procesos que
  ya se ejecutaron. El lanzador ELF se compila en Linux y tambien se
  verifico desde Rust 1.99.1 hacia x86_64-unknown-linux-musl.
- `alacritty.toml` y `terminal-bashrc`: negro neón, cian/violeta,
  indicador de kernel y RAM disponible reales, prompt de dos líneas.
  El archivo rc carga el bashrc del usuario y no lo reescribe. Si existe
  configuracion Alacritty personal, se usa esa en lugar de la del sistema.
  ULTRA_TERMINAL_NO_STYLE=1 desactiva el estilo del shell.
- Super+Enter, Ctrl+Alt+T, icono dock, menús y paneles: ultra-terminal.
  Super+Shift+Enter: Foot de rescate. Cage conserva su ruta original.
- Ctrl+Shift+C/V copia y pega; Ctrl+C sigue siendo SIGINT. OSC52
  OnlyCopy: no se permite lectura arbitraria del portapapeles por escapes.

Banco del 25 dic. 2026: QEMU 4 GiB, disco sintético, compositor Hyprland
software, terminal UID1000, CapEff=0, NoNewPrivs=1; ldd sin not found.
7 pruebas del lanzador Rust en Windows y 7 en Linux, 9/9 controles Super,
11 controles de menús. Se pegó una cadena sintética con Ctrl+Shift+V
en un programa que la leyó; se seleccionó otra cadena con ratón tablet
virtual de QEMU y Ctrl+Shift+C; wl-paste devolvió el texto exacto.
Capturas framebuffer no simuladas: build/terminal-qemu-20261225-115527.
No se tocó el portapapeles real de Windows ni se usó la GPU del usuario.

Reproducción:
```
rustup target add x86_64-unknown-linux-musl
rustc --edition=2021 --target x86_64-unknown-linux-musl -C linker=rust-lld -C opt-level=2 -C panic=abort -C strip=symbols src/rootfs/terminal-rust/main.rs -o build/terminal-rust/ultra-terminal
rustc --edition=2021 --target x86_64-unknown-linux-musl -C linker=rust-lld --test -C strip=symbols src/rootfs/terminal-rust/main.rs -o build/terminal-rust/terminal-tests-linux
python -B scripts/probar_terminal_qemu.py --erofs build/oom-qemu-20261225-113441/sistema-pc.erofs
```

El banco `--package` exige la base EROFS instalada con SHA 51c37835,
crea discos nuevos aislados y solo exporta si las pruebas pasan; no escribe
A:. Para una nueva compilación completa, instalar.sh se integra en el
taller; conserva Foot y exige comprobar dependencias. No se ha medido
latencia ni rendimiento en RTX 3060 al metal.

Imagen candidata de terminal: build/terminal-qemu-20261225-115702/sistema-pc.erofs
(2.917.842.944 bytes, +5.406.720 sobre la imagen de memoria anterior).
SHA-256 afee92bef0bf2ec42643ee10ae410ee3e70b09c2352f90507487bb99b266c959;
fsck.erofs correcto. Arranque independiente de la imagen empaquetada
build/terminal-qemu-20261225-120122/serial.log: hashes de componentes
instalados correctos, 7 pruebas Rust, 9 Super, 11 controles menú, pruebas
tarjetas EWW, ventana Alacritty UID1000 sin capacidades, copiar/pegar exactos
con hardware de entrada virtual. No se sustituyeron componentes de la
imagen durante esa validación (solo fixtures en /tmp). A: no modificada
en esta segunda etapa; pendiente aprobación. Sigue siendo el mismo EFI.

## Etapa definitiva sin Foot (25 dic., 12:05)

Eddi solicitó reemplazar y retirar por completo el terminal gráfico anterior.
Retirar solo los 103 archivos exclusivos del paquete Foot, comprobar que
ningún otro paquete depende de él, eliminar su registro local y conservar
intactos los archivos personales. Si pacman está disponible usar su
desinstalación normal; en el laboratorio mínimo se usa el inventario de
paquetes. `/usr/bin/foot` no existe. El único nombre antiguo que queda es
`/usr/local/bin/foot -> ultra-terminal`, enlace necesario porque el EFI
anterior llama a foot sin argumentos en la recuperación. No carga el
programa antiguo. Cage usa Alacritty y la consola de núcleo permanece.

Sin motor duplicado. La personalización crea un TOML administrado por ULTRA
en HOME, respeta el TOML Alacritty explícito y no modifica archivos Foot
históricos de usuarios. El control de selección/cursor rojo/cian, preservación
de configuración explícita y paleta pasó como UID1000.

Imagen final sin Foot: build/terminal-qemu-20261225-121021/sistema-pc.erofs
(2.917.396.480 bytes, 446.464 menos que la candidata anterior).
SHA-256 7d026241bf64147c77861f993698b81c2dbf58f25af413421ad3cb4b485f5cbf.
Validación independiente de imagen empaquetada: todos los hashes, ausencia
del ejecutable Foot, alias correcto, prueba de acento, 7 Rust, 9 Super, 11
menús y tarjetas EWW, copiar/pegar por teclado/ratón virtual, Cage con EFI
antiguo y retorno a consola por exit. Sin cambio de EFI. En metal aún debe
probarse el driver NVIDIA y las partidas; no se afirma mejora de FPS por
eliminar un terminal inactivo.
