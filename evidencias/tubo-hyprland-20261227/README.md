# ULTRA | TUBO + Hyprland Ónix, 27 dic 2026

Imagen candidata PC: 2.960.855.040 bytes.
SHA-256: 1664772bd38e6100b31b84b0e505913d482b36019227a1714be41401bb181bc9.
Base: Grafito 0.57, SHA 289bf54e267721e5e7c902b7ec4f87430869fb4516b5cd0fe4c2764c3ad97df9.
Artefacto local build/ultra-tubo-hyprland-20261227-115944/sistema-pc.erofs.
A: no modificado. No se instala hasta autorización del usuario.

7 archivos cambiados: manifiesto imagen.json. EROFS fsck/montaje correcto.
Comparación por contenido, metadatos, xattrs, enlaces y rutas:
168.908 entradas restantes idénticas, 5.509.680.298 bytes regulares
verificados. No se modifica Grafito 0.50/0.57 ni EFI.

- TUBO: 20/20 política y 10/10 latencia en Linux QEMU;
  rechaza dispositivo incorrecto y usuario no privilegiado.
- Ónix: 5/5 pruebas de generación de tema y rutas; Hyprland 0.57
  instalado en imagen verificó config ok. En verificación sin sesión
  se registra un socket IPC no disponible, no un error de config.
- Guardado idempotente: 4/4 Linux QEMU; archivo idéntico conserva
  identidad/fecha; cambiar reloj solo Waybar, aviso solo Mako,
  cursor no reinicia la barra ni el fondo.
- ULTRA_TUBO_BOOT_PASS: menú E conserva 0.50, 0.57 y Hyprland;
  7 SHA presentes, entrada ultra io probar tubo funciona y rechaza
  /juegos no identificado en la VM.
- HYPRLAND_ONIX_VM_SCREENSHOTS_PASS: Hyprland real por software
  en QEMU con pantalla virtual 1280x800 y 3 GiB RAM. Se abrieron
  Alacritty y Mousepad, tag ultra-relacionada presente en Alacritty
  por Super+Ctrl+Y, segunda ventana dorada, ventana maximizada por
  Super+F12. No son maquetas ni RTX física. Los botones de barra
  enlazan las mismas acciones, clic no validado todavía.
- Las capturas PNG son conversión sin pérdida de PPM de QEMU.
  No se atribuye rendimiento de juegos ni SSD real a la VM.
- Retirados solo temporales propios al concluir, sin retirar backups.

Pendiente: instalación con respaldo y medición física de tiempos de carga
y E/S por perfiles. Mantener el perfil predeterminado hasta validar.
