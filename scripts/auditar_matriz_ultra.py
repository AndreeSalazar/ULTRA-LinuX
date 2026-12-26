
#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Inventory every packaged unit and local source/asset mapped by SUPER GRAFO.

No filesystem mutations outside the report directory. No package removal, no
software execution, no assertion that a package's presence proves usability.
"""
from pathlib import Path
from collections import Counter, defaultdict, deque
import argparse, csv, hashlib, io, json, re, tarfile

p=argparse.ArgumentParser()
p.add_argument("--root",default=".")
p.add_argument("--sg",default="build/super-grafo-matriz-20261226")
p.add_argument("--archive",default="build/ultra-pkg-inventory-20261226-040958")
p.add_argument("--out",default="docs/auditoria-ultra-2026-12-26")
a=p.parse_args()
r=Path(a.root).resolve();sg=(r/a.sg).resolve();arch=(r/a.archive).resolve();out=(r/a.out).resolve()
assert all(x.is_relative_to(r) for x in (sg,arch,out));out.mkdir(parents=True,exist_ok=True)
def sha(p):
 with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def tsv(n,fields,rows):
 with (out/n).open("w",encoding="utf-8",newline="") as f:
  w=csv.DictWriter(f,fieldnames=fields,delimiter="\t",extrasaction="ignore")
  w.writeheader();w.writerows(rows)
def read(p):return (r/p).read_text(encoding="utf-8-sig")
def md(v):return str(v).replace("|","\\|").replace("\n"," ")
provenance=json.loads((arch/"provenance.json").read_text())
assert provenance["erofs_sha256"]=="140bce5c629cc208109a703fe49329e7d4fd2452a76fb5b94fb223f6ec1332bf"
assert sha(arch/"desc.tar.gz")==provenance["archive_sha256"]
proof=read("evidencias/ultra-e-menu-2026-12-26/report-boot.txt")
assert "ULTRA_E_FULL_COMPARE_PASS unchanged_entries=168870" in proof
assert "ULTRA_E_BOOT_049_PASS" in proof
install=json.loads(read("evidencias/ultra-e-menu-2026-12-26/installation.json"))
assert install["backup_sha256"]==provenance["erofs_sha256"]
raw=read("evidencias/ultra-pkg-2026-12-26/inventario.tsv")
rows=[x.split("\t") for x in raw.splitlines()]
packages={x[1]:x for x in rows if x[0]=="PACKAGE"}
assert len(packages)==582
# Reuse authenticated-by-hash archive of local DB metadata, never extract paths.
desc={}
with tarfile.open(arch/"desc.tar.gz","r:gz") as tf:
 for m in tf:
  assert m.isfile() and re.fullmatch(r"[A-Za-z0-9@._+~:-]+/desc",m.name) and 0<m.size<=65536
  fields={};key=None
  for line in tf.extractfile(m).read().decode("utf8").splitlines():
   if line.startswith("%") and line.endswith("%"):key=line[1:-1];fields[key]=[]
   elif key and line:fields[key].append(line)
  name=fields["NAME"][0];assert name not in desc
  assert packages[name][2]==fields["VERSION"][0]
  desc[name]=fields
assert set(desc)==set(packages)
recipe={x.strip() for x in read("src/paquetes-rust/direct-pc.txt").splitlines() if x.strip() and not x.startswith("#")}
assert len(recipe)==100
deps=defaultdict(list);rev=defaultdict(set);dep_rows=[]
for x in rows:
 if x[0]!="DEPENDS":continue
 _,name,expr,kind,candidates=x
 cand=[v for v in candidates.split(",") if v]
 deps[name].append((expr,kind,cand))
 for c in cand:
  if c in packages:rev[c].add(name)
 dep_rows.append({"paquete":name,"requisito":expr,"tipo":kind,"candidatos":",".join(cand),"estado":"NOMBRE_CANDIDATO_NO_ABI" if cand else "SIN_CANDIDATO"})
assert len(dep_rows)==2852
roots=defaultdict(set)
for start in sorted(recipe&packages.keys()):
 seen={start};q=deque([start])
 while q:
  n=q.popleft();roots[n].add(start)
  for _,_,candidates in deps[n]:
   for v in candidates:
    if v in packages and v not in seen:seen.add(v);q.append(v)
# Primary functional family; lib32 is kept distinct, secondary family inherited.
groups={
"Base y ABI": """acl attr bash binutils coreutils db5.3 diffutils elfutils file filesystem findutils gawk gcc-libs gdbm glibc grep gzip iniparser kbd kmod less libbsd libcap libcap-ng libelf libevent libffi libgcc libmd libnsl libstdc++ libtirpc libunwind lsb-release ncurses popt procps-ng psmisc readline sed shadow slang systemd systemd-libs tar tzdata util-linux util-linux-libs libatomic libgomp libquadmath libgfortran libobjc libasan libhwasan liblsan libtsan libubsan liburing libtraceevent libtracefs libpfm""",
"Compresión y formatos": """brotli bzip2 libarchive libdeflate libzip lz4 lzo xz zlib zlib-ng zstd xxhash libpng libjpeg-turbo giflib libavif libjxl libwebp libtiff libexif jbigkit openjpeg2 libimagequant lcms2 libyuv expat libxml2 libxslt json-c json-glib jsoncpp jansson pugixml tomlplusplus sqlite lmdb tdb""",
"Seguridad e identidad": """audit bubblewrap ca-certificates ca-certificates-mozilla ca-certificates-utils cryptsetup gcr gcr-4 gnome-keyring gnutls keyutils krb5 leancrypto libgcrypt libgpg-error libldap libp11-kit libseccomp libsecret libsasl libtasn1 libverto libxcrypt libxcrypt-compat nettle nspr nss openssh openssl p11-kit pam pambase polkit tpm2-tss xdg-dbus-proxy""",
"Red y conectividad": """avahi bluez-libs chrony curl dhcpcd ethtool glib-networking gpsd gssdp gupnp gupnp-igd iana-etc iproute2 iptables libasyncns libdaemon libidn2 libmnl libnetfilter_conntrack libnfnetlink libnftnl libnghttp2 libnghttp3 libngtcp2 libnice libnl libnm libpcap libproxy libpsl libsoup3 libssh2 libusb libusbmuxd libimobiledevice libimobiledevice-glue libplist nftables pps-tools""",
"Discos y dispositivos": """device-mapper e2fsprogs fuse-common fuse3 hidapi hwdata libbpf libevdev libgudev libinput libpciaccess libwacom linux-api-headers linux-firmware-realtek linux-firmware-whence lm_sensors lsof mtdev numactl pciutils perf upower usbutils""",
"GPU y gráficos": """aom cairo cairomm cairomm-1.16 dav1d egl-gbm egl-wayland egl-wayland2 egl-x11 eglexternalplatform fcft glew glfw glslang glu hyprgraphics libdecor libdisplay-info libdrm libepoxy libei libliftoff libglvnd libva mesa mesa-utils nvidia-utils pixman resvg spirv-tools vulkan-icd-loader vulkan-tools vulkan-validation-layers wayland wayland-protocols wlroots0.20""",
"X11 y compatibilidad": """xcb-proto xcb-util xcb-util-errors xcb-util-image xcb-util-keysyms xcb-util-renderutil xcb-util-wm xkeyboard-config xorg-fonts-encodings xorg-server-common xorg-setxkbmap xorg-xkbcomp xorg-xprop xorg-xrandr xorg-xwayland xorgproto libfontenc libice libsm libx11 libxau libxcb libxcomposite libxcursor libxcvt libxdamage libxdmcp libxext libxfixes libxfont2 libxft libxi libxinerama libxkbcommon libxkbcommon-x11 libxkbfile libxmu libxrandr libxrender libxshmfence libxss libxt libxtst libxv libxxf86vm""",
"Escritorio y rescate": """aquamarine awww cage cliphist default-cursors fuzzel grim hyprcursor hyprland hyprland-guiutils hyprlang hyprtoolkit hyprutils hyprwire mako seatd slurp swaybg waybar wl-clipboard xdg-desktop-portal xdg-desktop-portal-gtk xdg-user-dirs xdg-utils desktop-file-utils playerctl""",
"Interfaz y fuentes": """adwaita-cursors adwaita-fonts adwaita-icon-theme adwaita-icon-theme-legacy at-spi2-core atkmm dconf enchant exo fontconfig freetype2 fribidi gdk-pixbuf2 glyph glycin graphene graphite gsettings-desktop-schemas gsettings-system-schemas gtk-layer-shell gtk-update-icon-cache gtk3 gtk4 gtkmm-4.0 gtkmm3 gtksourceview4 harfbuzz harfbuzz-icu hicolor-icon-theme hyphen icu iso-codes libadwaita libcloudproviders libcolord libcanberra libcups libdatrie libdbusmenu-glib libdbusmenu-gtk3 libnotify libsigc++ libsigc++-3.0 libthai libstemmer libxfce4ui libxfce4util libraqm librsvg otf-font-awesome pango pangomm pangomm-2.48 papirus-icon-theme shared-mime-info startup-notification ttf-dejavu ttf-jetbrains-mono webkit2gtk-4.1 woff2 xfconf""",
"Audio y multimedia": """alsa-card-profiles alsa-lib alsa-plugins alsa-topology-conf alsa-ucm-conf alsa-utils flac gst-plugins-bad-libs gst-plugins-base-libs gstreamer jack2 lame libebur128 libfdk-aac libfreeaptx liblc3 libldac libmpdclient libmysofa libogg libpipewire libpulse libsamplerate libsndfile libvorbis libwireplumber lilv lv2 mpg123 opus orc pavucontrol pipewire pipewire-alsa pipewire-audio pipewire-pulse rav1e sbc serd sndio sord sound-theme-freedesktop spandsp sratom svt-av1 vmaf webrtc-audio-processing-1 wireplumber zix""",
"Juegos y compatibilidad Win": """mangohud steam steam-devices umu-launcher libmanette""",
"Desarrollo y matemáticas": """abseil-cpp blas cblas clang clang-libs compiler-rt duktape fftw fmt gcc git gperftools gtest highway jansson lapack libedit libginac libisl libmpc libsysprof-capture libtool llvm llvm-libs llvm-lit lua lua54 mpdecimal mpfr muparser perl perl-error perl-mailtools perl-timedate pkgconf python python-cbor2 python-contourpy python-cycler python-dateutil python-fonttools python-kiwisolver python-matplotlib python-numpy python-packaging python-pillow python-pyparsing python-pyzstd python-six python-urllib3 python-xlib python-xxhash qhull rustup spdlog re2""",
"Aplicaciones y utilidades": """mousepad thunar zenity ministream tinysparql libgtop""",
"IPC y bibliotecas comunes": """dbus dbus-broker dbus-broker-units dbus-units sdbus-cpp glib2 glibmm glibmm-2.68 gmp libunistring libutf8proc libtatsu libdaemon libsysprof-capture libnsl libevent libffi libcap libcap-ng libedit libatomic libmd libpcre2 pcre pcre2 libproxy libstemmer libbsd liburing libtraceevent libunwind"""
}
family={}
# First assignment wins, so duplicates in broad common group do not hide a specialist.
for cat,items in groups.items():
 for n in items.split():family.setdefault(n,cat)
def cat(n):
 if n.startswith("lib32-"):return "Multilib 32 bits"
 if n in family:return family[n]
 # Keep the remaining packages visible, not silently classified as verified.
 return "Biblioteca transversal / revisar"
# Evidence applies to a component/path, not a package's entire upstream test suite.
special={
"awww":("OPCIONAL_RECETA","Motor de fondo vivo opcional instalado; sin raíz en las 100 solicitudes fijas","scripts/build-baseline.sh","Medir si sigue siendo necesario en Hyprland de rescate; no retirar automáticamente","P2"),
"nvidia-utils":("EVIDENCIA_METAL_HISTORICA","Vulkan/KMS físico 0.46; 0.49 pendiente","docs/GRAFITO-DMA-041.md","Mantener driver compatible; verificar 0.49 y versión de módulo/usuariospace","P0"),
"xorg-xwayland":("PARCIAL","Xlib QEMU pasa, GLAMOR/DRI3 desactivados","evidencias/grafito-049-qemu-2026-12-26/report.txt","Validar aceleración, sincronización DMA y Steam real","P0"),
"steam":("PARCIAL","Prueba anterior XOpenDisplay falló; X11 software luego pasó en fixture","docs/ULTRA-AUDITORIA-SUPER-GRAFO-2026-12-26.md","Probar Steam GUI, biblioteca y juego en METAL","P0"),
"hyprland":("RESCATE","Sesión física histórica; preservada y ruta PTY verificada","evidencias/ultra-e-menu-2026-12-26/report-boot.txt","Mantener hasta equivalencia y retorno seguro de Grafito","P1"),
"cage":("RESCATE","Sesión temporal histórica; ruta de rescate preservada","docs/GRAFITO-SESION-039.md","Conservar terminal gráfica de emergencia","P1"),
"vulkan-icd-loader":("EVIDENCIA_SUBSISTEMA","QEMU Vulkan software y ruta física anterior, no test unitario del paquete","evidencias/grafito-049-qemu-2026-12-26/report.txt","Validar ICD en 0.49 METAL","P0"),
"libdrm":("EVIDENCIA_SUBSISTEMA","KMS TEST_ONLY, scanout y restauración verificados","evidencias/grafito-049-qemu-2026-12-26/report.txt","Mantener y verificar recuperación VT física","P0"),
"wayland":("EVIDENCIA_SUBSISTEMA","Clientes GTK y X11 de software verifican la ruta; popups pendientes","evidencias/grafito-049-qemu-2026-12-26/report.txt","Completar xdg-popup, subsurfaces y protocolos","P0"),
"gdk-pixbuf2":("EVIDENCIA_SUBSISTEMA","Importación de imagen sintética en laboratorio","docs/ULTRA-AUDITORIA-SUPER-GRAFO-2026-12-26.md","Probar selector interactivo y escalado en METAL","P1"),
"gtk3":("EVIDENCIA_SUBSISTEMA","Cliente GTK Wayland y diálogos en QEMU","evidencias/grafito-049-qemu-2026-12-26/report.txt","Probar popups y portales físicos","P0"),
"systemd":("PARCIAL","Se utiliza udevd; no es PID1 de ULTRA","scripts/build-baseline.sh","Inventariar interfaces udev, sustituir solo si hay equivalente probado","P2"),
"filesystem":("PENDIENTE_INDEPENDENCIA","Esqueleto de distribución presente en metadata","docs/ULTRA-INDEPENDENCIA-ARCH.md","Definir jerarquía, enlaces y permisos propios; no retirar en activo","P1"),
"pambase":("PENDIENTE_INDEPENDENCIA","Política de PAM presente en metadata","docs/ULTRA-INDEPENDENCIA-ARCH.md","Construir política de autenticación propia y pruebas de acceso/rescate","P1"),
"bzip2":("PILOTO_UPSTREAM","UPKG construido y combinado en laboratorio; proveedor instalado todavía distinto","src/paquetes-rust/README.md","Promover solo después de reproducibilidad y ABI del staging completo","P1"),
"zlib":("PILOTO_UPSTREAM","UPKG de familia real validado en laboratorio; no cambio activo","src/paquetes-rust/README.md","Repetir con dependientes reales y rollback","P1"),
"pipewire":("EVIDENCIA_METAL_HISTORICA","Audio físico histórico y configuración; 0.49 no certificado","docs/AUDIO-JUEGOS.md","Medir latencia, pérdida, volumen y modo juego en METAL","P1"),
"lib32-nvidia-utils":("PENDIENTE_INTEGRACION","Multilib requerido para juegos; no validado por paquete en 0.49","docs/ULTRA-INDEPENDENCIA-ARCH.md","Conservar versión emparejada y probar juegos 32-bit","P0")
}
default_actions={
"Base y ABI":"Conservar; reconstruir upstream en staging y verificar ABI/boot.",
"Compresión y formatos":"Conservar; piloto upstream por familia, hashes, consumidores, formatos y rollback.",
"Seguridad e identidad":"Conservar; revisar configuración, permisos y procedencia, probar autenticación y aislamiento.",
"Red y conectividad":"Conservar; verificar cliente real, DNS/TLS, reconexión y medición de red.",
"Discos y dispositivos":"Conservar; verificar dispositivo real, recuperación y operaciones no destructivas.",
"GPU y gráficos":"Conservar; comprobar interoperabilidad, sincronización, resolución y recuperación en metal.",
"X11 y compatibilidad":"Conservar; medir clientes X11, entrada, DRI3/GLAMOR y limpieza.",
"Escritorio y rescate":"Conservar rescate; clasificar llamadas de sesión y medir equivalencia antes de retirar.",
"Interfaz y fuentes":"Conservar; probar aplicaciones, textos, selector, escalado y tema.",
"Audio y multimedia":"Conservar; validar audio/decodificación real, latencia y consumo.",
"Juegos y compatibilidad Win":"Conservar; verificar Steam/Proton/ABI, GPU y juegos reales.",
"Multilib 32 bits":"Conservar; verificar ABI 32-bit, SONAME y juego real; no inferir proveedor por nombre.",
"Desarrollo y matemáticas":"Separar taller de runtime cuando el grafo de uso lo permita; verificar consumidores.",
"Aplicaciones y utilidades":"Comprobar si se usa en sesión diaria o rescate; medir antes de retirar.",
"IPC y bibliotecas comunes":"Conservar; verificar consumidores y ABI antes de cambiar proveedor.",
"Biblioteca transversal / revisar":"Revisar descripción y consumidores; no retirar por falta de prueba."
}
pkout=[]
for n,x in sorted(packages.items()):
 d=desc[n];c=cat(n);ds=deps[n];names_ok=all(bool(z[2]) and all(v in packages for v in z[2]) for z in ds)
 # There are no claims of per-package certification merely from name closure.
 result,evidence,ref,action,pr=special.get(n,("PENDIENTE_PRUEBA_INDIVIDUAL","Registro y candidatos en inventario; no ejecución individual","evidencias/ultra-pkg-2026-12-26/inventario.tsv",default_actions[c],"P1" if c in ("GPU y gráficos","X11 y compatibilidad","Juegos y compatibilidad Win","Multilib 32 bits","Seguridad e identidad") else "P2"))
 packager=" ".join(d.get("PACKAGER",[]))
 pkout.append({"paquete":n,"version":x[2],"categoria":c,"subfamilia":cat(n.removeprefix("lib32-")) if n.startswith("lib32-") else c,"descripcion_upstream":" ".join(d.get("DESC",[])),"arquitectura":x[4],"razon":"DEPENDENCIA" if x[5]=="1" else "EXPLICITA" if x[5]=="0" else "NO_ESPECIFICADA","bytes_declarados":x[6],"solicitud_receta":"SI" if n in recipe else "NO","origen_registro":"ARCH_DOMINIO_PACKAGER" if "@archlinux.org" in packager.lower() else "OTRO_O_NO_DECLARADO","independencia":"NO_CERTIFICADA_PROVEEDOR_ACTUAL","inventario":"CUMPLE_REGISTRO_VERIFICADO","dependencias_nombre":"CUMPLE_CANDIDATOS" if names_ok else "NO_CUMPLE","dep_total":len(ds),"dep_multiples_proveedores":sum(len(z[2])>1 for z in ds),"dep_restriccion":sum(any(ch in z[0] for ch in "=<>") for z in ds),"consumidores_directos":len(rev[n]),"raices_receta_candidatas":len(roots[n]),"raices":";".join(sorted(roots[n])),"estado_funcional":result,"evidencia":evidence,"referencia":ref,"mejora":action,"prioridad":pr})
assert len(pkout)==582 and len({x["paquete"] for x in pkout})==582
tsv("PAQUETES.tsv",list(pkout[0]),pkout)
tsv("DEPENDENCIAS.tsv",list(dep_rows[0]),dep_rows)
missing=[]
for n in sorted(recipe-packages.keys()):
 missing.append({"solicitud":n,"categoria":cat(n),"estado":"NO_CUMPLE_PRESENCIA_EN_METADATA","nota":"No consta por nombre; no prueba ausencia de binarios o funcionalidades.","accion":"Comprobar proveedor, archivo instalado y receta; no eliminar ni reinstalar a ciegas."})
tsv("RECETA-FALTANTES.tsv",list(missing[0]),missing)
# File-level matrix, exact list queried from SUPER GRAFO.
records=json.loads((sg/"archivos.json").read_text(encoding="utf8"))
summary=json.loads((sg/"resumen.json").read_text(encoding="utf8"))
helpers={
"Arranque y sesiones":"e ultra-entrar ultra-escritorio ultra-menu ultra-grafito-sesion ultra-sesion ultra-sesion-control ultra-cliente ultra-hyprland ultra-iniciar-escritorio ultra-verificar-escritorio ultra-desktop-session",
"Seguridad y actualizaciones":"probar-caja ultra-actualizar ultra-respaldo ultra-revisar-proyecto ultra-incidente ultra-verificar-escritorio",
"Almacenamiento y archivos":"ultra-archivos ultra-bibliotecas ultra-bibliotecas.py ultra-buscar-archivos ultra-comprobar-datos ultra-discos ultra-espacio ultra-personal ultra-preparar-bibliotecas ultra-reparar-juegos ultra-vigilar-almacenamiento ultra-usb",
"Red y hora":"ultra-hora ultra-informe-red ultra-preparar-hora ultra-preparar-red ultra-puntero-red",
"Audio":"ultra-audio ultra-sonido",
"GPU y pantalla":"ultra-graficos ultra-pantallas ultra-preparar-nvidia ultra-informe-gpu ultra-captura",
"Recursos y diagnóstico":"ultra_termica.py ultra-cpu-control ultra-energia ultra-equipo ultra-eventos-kernel ultra-io-perfil ultra-latencia ultra-medir-recursos ultra-medir-sesion ultra-oom ultra-preparar-limites ultra-salud ultra-vigilante",
"Juegos y aplicaciones":"steam ultra-brave ultra-brave.py ultra-diagnostico-gta ultra-diagnostico-juego ultra-discord ultra-gog-cyberpunk ultra-heronite ultra-heronite-appimage ultra-hud ultra-hud-heronite ultra-juegos ultra-juegos-vivo ultra-modo-juego ultra-preparar-juegos ultra-preparar-warframe ultra-preparar-windows ultra-steam-protocolo ultra-steam-warframe ultra-windows",
"Interfaz y ergonomía":"ultra ultra-ambiente ultra-aplicaciones ultra-centro ultra-crear-fondo ultra-entrada ultra-escritorio-ir ultra-fondo-vivo ultra-personalizar ultra-portapapeles ultra-super ultra-tarjetas ultra-tema"
}
hmap={n:c for c,ns in helpers.items() for n in ns.split()}
evidence_by={
"Arranque y sesiones":("INTEGRACION_QEMU","evidencias/ultra-e-menu-2026-12-26/report-boot.txt","Verificar arranque, recuperación y sincronía E/daily en metal."),
"Arranque C y EFI":("INTEGRACION_QEMU","docs/ARRANQUE-SIN-GRUB.md; evidencias/ultra-e-menu-2026-12-26/report-boot.txt","Conservar mínimo privilegio, validar todos los perfiles y respaldo."),
"Seguridad y actualizaciones":("PARCIAL","docs/ACTUALIZACIONES-FIRMADAS.md; docs/COBERTURA-UB.md","Completar activación A/B, anti-rollback y falla de energía; no extrapolar pruebas."),
"Guardianes producción":("PARCIAL","docs/COBERTURA-UB.md","Revalidar cobertura y seguridad de límites; no certificar ausencia de UB."),
"Guardianes laboratorio":("LABORATORIO","docs/COBERTURA-UB.md","Separar minas intencionales y no confundir con producción."),
"Caja y aislamiento":("PARCIAL","docs/GUARDIAN-PRIVILEGIOS.md; docs/GUARDIAN-SYSCALLS.md","Pruebas de aislamiento, permisos, recursos y recuperación."),
"Almacenamiento y archivos":("EVIDENCIA_SUBSISTEMA","docs/ULTRA-ARCHIVOS-RAM.md; docs/ALMACENAMIENTO-C.md","Probar copia, mover, portales, USB, nombres y errores en metal."),
"Red y hora":("EVIDENCIA_METAL_HISTORICA","docs/RED-RENDIMIENTO.md","Medir negociación, pérdida y latencia actual; no forzar velocidad."),
"Audio":("EVIDENCIA_METAL_HISTORICA","docs/AUDIO-JUEGOS.md","Probar latencia, salida y control real en Grafito."),
"GPU y pantalla":("PARCIAL","docs/GRAFITO-DMA-041.md; evidencias/grafito-049-qemu-2026-12-26/report.txt","Validar 1080p 74.97 Hz, p95, HDR/escalado según soporte."),
"Recursos y diagnóstico":("EVIDENCIA_SUBSISTEMA","docs/AUDITORIA-RAM-2026-12-25.md; docs/OOM-Y-MICROTIRONES.md","Medir PSS, presión, zram y latencia durante carga real."),
"Juegos y aplicaciones":("PARCIAL","docs/STEAM-WINDOWS.md; docs/CONTINUIDAD-JUEGOS-2026-10-24.md","Validar Steam/Heronite, juego y driver con DRI3/GLAMOR."),
"Interfaz y ergonomía":("PARCIAL","docs/PORTAPAPELES.md; evidencias/grafito-049-qemu-2026-12-26/report.txt","Completar experiencia real, menús, notificaciones, personalización."),
"Grafito KMS / Vulkan":("INTEGRACION_QEMU","evidencias/grafito-049-qemu-2026-12-26/report.txt","Separar render/presentación, revisar sincronización, prueba METAL."),
"Grafito Wayland/X11":("PARCIAL","evidencias/grafito-049-qemu-2026-12-26/report.txt","xdg-popup, subsurfaces, foco/grabs, portal y DRI3 pendientes."),
"Grafito geometría / shell":("INTEGRACION_QEMU","evidencias/grafito-049-qemu-2026-12-26/report.txt","Mejorar dock, vista de ventanas y animaciones con evidencia."),
"ULTRA PKG":("PILOTO_LABORATORIO","src/paquetes-rust/README.md; evidencias/ultra-pkg-family-2026-12-26","Resolver versiones/ABI, confianza, bootstrap y activación."),
"Herramientas Rust Ring 3":("EVIDENCIA_SUBSISTEMA","docs/AUDITORIA-RAM-2026-12-25.md; docs/ULTRA-ARCHIVOS-RAM.md","Benchmarks equivalentes, ejecución real y compatibilidad."),
"Laboratorio gráfico":("LABORATORIO","docs/GRAFITO-MAPA-SUPER-GRAFO.md","No activar sobre producción sin test y perfil."),
"Pruebas y verificación":("PRUEBA_DEFINIDA","scripts/probar_e_menu_boot.py; evidencias/","Ejecutar la prueba correspondiente al cambio, actualizar evidencia."),
"Construcción y empaquetado":("HERRAMIENTA_TALLER","scripts/build-baseline.sh; docs/ULTRA-INDEPENDENCIA-ARCH.md","Asegurar construcción repetible, hashes y no mutar raíz activa."),
"Configuración / activos":("CONFIGURACION","src/rootfs/; docs/","Validar manifiesto, permisos, versión y ruta activa."),
"Aplicaciones propias":("PENDIENTE_PRUEBA_INDIVIDUAL","src/apps/","Identificar punto de entrada y verificar aplicación real."),
"Artefacto o documentación":("NO_EJECUTABLE","Ruta indexada en SUPER GRAFO","Mantener licencia, procedencia y consistencia documental."),
"Fuente o herramienta por revisar":("PENDIENTE_PRUEBA_INDIVIDUAL","Mapa de SUPER GRAFO","Identificar ruta de ejecución y añadir prueba focalizada.")
}
def source_family(path):
 q=Path(path);name=q.name
 if path.startswith("scripts/"):
  if name.startswith(("probar","auditar","verificar","test_","check_","inventario","validar","medir")):return "Pruebas y verificación"
  return "Construcción y empaquetado"
 if path.startswith("src/rootfs/bin/"):
  return hmap.get(name,"Fuente o herramienta por revisar")
 if path.startswith(("src/rootfs/etc/","src/rootfs/desktop/","src/rootfs/fuentes/","src/rootfs/modprobe/","config/","src/logo/")):return "Configuración / activos"
 if path.startswith("src/rootfs/") and "-rust/" in path:return "Herramientas Rust Ring 3"
 if path.startswith("src/caja/"):return "Caja y aislamiento"
 if path in ("src/guardian/ultra_guard.c","src/guardian/ultra_guard.h"):return "Guardianes producción"
 if path=="src/guardian/minas.c":return "Guardianes laboratorio"
 if path=="src/rootfs/crear-tema.py":return "Construcción y empaquetado"
 if path.startswith("src/guardian/produccion/"):return "Guardianes producción"
 if path.startswith(("src/guardian/laboratorio/","Museo/","C++/","ASM/")):return "Guardianes laboratorio"
 if path.startswith("src/paquetes-rust/"):return "ULTRA PKG"
 if path.startswith("src/compositor-rust/kms-lab/"):return "Grafito KMS / Vulkan"
 if path.startswith("src/compositor-rust/wayland-lab/"):return "Grafito Wayland/X11"
 if path.startswith("src/compositor-rust/render-lab/"):return "Laboratorio gráfico"
 if path.startswith("src/compositor-rust/vulkan-lab/"):return "Grafito geometría / shell" if name in ("shell_state.rs","shell_scene.rs","desktop_scene.rs","prisma.rs","chrome.wgsl","motion.rs") else "Laboratorio gráfico"
 if path.startswith("src/compositor-rust/"):return "Grafito geometría / shell"
 if path.startswith("src/apps/"):return "Aplicaciones propias"
 if path.startswith("src/") and len(q.parts)==2:return "Arranque C y EFI"
 if q.suffix.lower() in (".md",".txt",".json",".svg",".png",".jpg",".ttf",".woff",".ppm",".lock"):return "Artefacto o documentación"
 return "Fuente o herramienta por revisar"
# Explicit known gaps or stronger evidence. No blanket file-level pass.
overrides={
"src/compositor-rust/wayland-lab/src/lib.rs":("NO_CUMPLE_CONTRATO_POPUP","new_popup/reposition_request descartan popup; revisar posición, grab y cierre","docs/ULTRA-AUDITORIA-SUPER-GRAFO-2026-12-26.md","P0"),
"src/compositor-rust/wayland-lab/src/x11.rs":("PARCIAL_X11","X11 software QEMU; GLAMOR/DRI3 desactivados","evidencias/grafito-049-qemu-2026-12-26/report.txt","P0"),
"src/compositor-rust/kms-lab/src/vulkan_bridge.rs":("INTEGRACION_QEMU_CON_DEUDA","Concentración de render/scanout/FFI; 49 señales históricas, modularizar sin perder pruebas","evidencias/grafito-049-qemu-2026-12-26/report.txt","P0"),
"src/compositor-rust/kms-lab/src/wallpaper.rs":("INTEGRACION_QEMU","Textura estática, una carga, staging liberado; falta selector físico","evidencias/grafito-049-qemu-2026-12-26/report.txt","P1"),
"src/rootfs/bin/ultra-menu":("INTEGRACION_QEMU","E 0.49 arranca y muestra versión; pendiente metal","evidencias/ultra-e-menu-2026-12-26/report-boot.txt","P0"),
"src/rootfs/bin/ultra-grafito-sesion":("INTEGRACION_QEMU","E verifica ELF 0.49; pendiente metal real","evidencias/ultra-e-menu-2026-12-26/report-boot.txt","P0"),
"src/rootfs/bin/ultra-hyprland":("RESCATE_PRESERVADO","Ruta PTY verificada e imagen comparada; mantener","evidencias/ultra-e-menu-2026-12-26/report-boot.txt","P1"),
}
asset_ext={".png",".jpg",".jpeg",".webp",".ttf",".woff",".woff2",".svg",".ppm",".bin",".lock",".md",".txt",".json",".toml",".ini",".conf",".service",".desktop",".shaders",".spv"}
filesout=[]
for path,v in sorted(records.items()):
 f=r/path;c=source_family(path);st,ref,action=evidence_by[c]
 # Evidence at family level is not a unit-test attribution.
 pr="P0" if c in ("Grafito KMS / Vulkan","Grafito Wayland/X11","Arranque y sesiones") else "P1" if c in ("Arranque C y EFI","Seguridad y actualizaciones","Guardianes producción","Caja y aislamiento","ULTRA PKG","Juegos y aplicaciones") else "P2"
 ev=ref
 if path in overrides:st,action,ev,pr=overrides[path]
 s=v.get("sospechas",{}) if isinstance(v,dict) else {};sig=s.get("lista",[]) if isinstance(s,dict) else []
 security=sum(x.get("eje")=="Seguridad" for x in sig)
 elegance=sum(x.get("eje")=="Elegancia" for x in sig)
 performance=sum(x.get("eje")=="Rendimiento" for x in sig)
 neigh=v.get("vecinos",[]) if isinstance(v,dict) else []
 refs=sorted({x.get("ruta","") for x in neigh if x.get("ruta")})
 if security and path not in overrides:st="REVISION_HEURISTICA";pr="P0";action="Validar invariante y contexto; no declarar UB sin prueba. "+action
 # Binary and non-executable assets are tracked separately; do not pretend they are functional units.
 ext=f.suffix.lower()
 if ext in {".md",".txt",".png",".jpg",".jpeg",".svg",".webp",".ttf",".woff",".woff2",".ppm",".json",".lock",".toml",".conf",".desktop",".ini",".service"} and path not in overrides:
  tipo="ACTIVO_CONFIG_DOC";st="NO_EJECUTABLE";action="Verificar procedencia, formato, hash y consumidor; "+action
 else:tipo="CODIGO_O_SCRIPT"
 if c in ("Pruebas y verificación","Guardianes laboratorio","Laboratorio gráfico"):tipo="LAB_O_PRUEBA" if tipo=="CODIGO_O_SCRIPT" else tipo
 note=""
 if f.stat().st_size<=256*1024 and tipo!="ACTIVO_CONFIG_DOC":
  try:
   text=f.read_text(encoding="utf-8-sig")
   for ln in text.splitlines()[:30]:
    a=ln.strip()
    if a.startswith(("# ","//!","// ","///","/*")) and "SPDX" not in a and len(a)>7:
     note=a.lstrip("#/!* ").strip()[:180];break
  except (UnicodeError,OSError):pass
 filesout.append({"ruta":path,"categoria":c,"tipo":tipo,"bytes":f.stat().st_size,"mapa_sg":"INDEXADO" if isinstance(v,dict) else "NO_DETALLE","estado":st,"alcance":"ARCHIVO/CONTRATO" if path in overrides else "FAMILIA; NO PRUEBA INDIVIDUAL","seguridad_heuristica":security,"elegancia_heuristica":elegance,"rendimiento_heuristica":performance,"vecinos_sg":len(refs),"relaciones":";".join(refs),"descripcion_fuente":note,"evidencia":ev,"mejora":action,"prioridad":pr})
assert len(filesout)==len(records)
tsv("COMPONENTES.tsv",list(filesout[0]),filesout)
matrix={"paquetes":len(pkout),"componentes":len(filesout),"sg":{k:summary[k] for k in ("archivos_indexados","archivos_leidos","dependencias","recortado") if k in summary},"categorias_paquetes":dict(Counter(x["categoria"] for x in pkout)),"estados_paquetes":dict(Counter(x["estado_funcional"] for x in pkout)),"categorias_componentes":dict(Counter(x["categoria"] for x in filesout)),"estados_componentes":dict(Counter(x["estado"] for x in filesout)),"sin_candidato":sum(x["dependencias_nombre"]!="CUMPLE_CANDIDATOS" for x in pkout),"raices_sin_alcance_candidato":sum(x["raices_receta_candidatas"]==0 for x in pkout),"recipe_present":len(recipe&packages.keys()),"recipe_missing":len(missing),"arch_packager":sum(x["origen_registro"]=="ARCH_DOMINIO_PACKAGER" for x in pkout),"image_sha":install["sha256"],"original_sha":provenance["erofs_sha256"]}
if (out/"CONTRATOS.tsv").is_file():
 with (out/"CONTRATOS.tsv").open(encoding="utf8",newline="") as f: contracts=list(csv.DictReader(f,delimiter="\t"))
 matrix["contratos"]=len(contracts);matrix["estados_contratos"]=dict(Counter(x["estado"] for x in contracts))
(out/"RESUMEN.json").write_text(json.dumps(matrix,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
print(json.dumps(matrix,ensure_ascii=False,indent=2))
