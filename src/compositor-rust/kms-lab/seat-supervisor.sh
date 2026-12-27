#!/usr/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
# Isolated one-shot seatd supervision. Bounded scanout only after the atomic and restore preflight.
set -euo pipefail
[[ $(id -u) == 0 && $(id -u ultra) == 1000 && $(id -g ultra) == 1000 ]] || exit 2
[[ $# == 2 ]] || exit 2
bin=$1; profile=$2
# Monotonic host boot time (10 ms resolution), no extra resident processes.
mono_ms() {
    local up whole frac
    read -r up _ < /proc/uptime || return 1
    [[ $up =~ ^[0-9]+\.[0-9][0-9]$ ]] || return 1
    IFS=. read -r whole frac <<< "$up"
    printf '%s' "$((10#$whole * 1000 + 10#$frac * 10))"
}
GRAFITO_BOOT_START_MS=$(mono_ms || printf 0)
last_startup=$GRAFITO_BOOT_START_MS
mark_startup() {
    local now; now=$(mono_ms) || return 0
    (( GRAFITO_BOOT_START_MS > 0 && now >= last_startup )) || return 0
    printf 'GRAFITO_STARTUP_STAGE stage=%s elapsed_ms=%s delta_ms=%s clock=boottime\n' "$1" "$((now-GRAFITO_BOOT_START_MS))" "$((now-last_startup))"
    last_startup=$now
}
[[ -x $bin ]] || exit 2
[[ $(sha256sum "$bin" | cut -d' ' -f1) == 124b4a8b3fd1f17917b5aa6ca4046f86f522825d48b9e6e910bde4461eb435e5 ]] || { echo 'SHA incorrecto'; exit 2; }
mark_startup binary_verified
for f in /proc/[0-9]*/comm; do
    read -r name < "$f" 2>/dev/null || continue
    case "$name" in Hyprland|start-hyprland|cage|grafito-wayland*) echo "Sesion activa: $name"; exit 2;; esac
done
install -d -m 0700 -o 0 -g 0 /run/ultra-escritorio
exec 9>/run/ultra-escritorio/lock
flock -n 9 || { echo 'Sesion ULTRA ocupada'; exit 2; }
[[ ! -e /run/seatd.sock && ! -L /run/seatd.sock ]] || { echo 'Socket seatd ocupado'; exit 2; }
case "$profile" in
    metal|metal-session)
        [[ -t 0 ]] || { echo 'Se requiere consola fisica'; exit 2; }
        unset SEATD_VTBOUND
        cards=()
        for entry in /sys/class/drm/card*; do
            n=${entry##*/}
            [[ $n =~ ^card[0-9]+$ && -c /dev/dri/$n ]] || continue
            [[ $(readlink -f "$entry/device") == */0000:29:00.0 && $(cat "$entry/device/vendor") == 0x10de && $(cat "$entry/device/device") == 0x2504 ]] || continue
            cards+=("/dev/dri/$n")
        done
        (( ${#cards[@]} == 1 )) || { echo 'No se encontro una RTX 3060 exacta'; exit 2; }
        card=${cards[0]}
        # Same preparation as ultra-sesion, without launching any compositor.
        export SYSTEMD_IGNORE_CHROOT=1
        for pair in fd:/proc/self/fd stdin:/proc/self/fd/0 stdout:/proc/self/fd/1 stderr:/proc/self/fd/2; do
            name=${pair%%:*}; target=${pair#*:}
            [[ -e /dev/$name || -L /dev/$name ]] || ln -s "$target" "/dev/$name"
        done
        if ! udevadm control --ping 2>/dev/null; then
            /usr/lib/systemd/systemd-udevd --daemon 9>&-
        fi
        udevadm trigger --action=add --type=subsystems
        udevadm trigger --action=add --type=devices
        udevadm settle --timeout=15
        mark_startup udev_ready
        /usr/bin/bash /usr/local/libexec/ultra-preparar-nvidia 9>&-
        echo 'GRAFITO_NVIDIA_PREP_PASS'
        mark_startup nvidia_ready
        /usr/bin/bash /usr/local/libexec/ultra-preparar-limites 9>&- || echo 'AMARILLO [LIMITES]: cgroup no disponible'
        # Reuse existing ULTRA device/network/storage preparation inside the private root.
        /usr/bin/bash /usr/local/libexec/ultra-preparar-red 9>&- || echo 'AMARILLO [RED]: red no disponible'
        mark_startup networking
        /usr/bin/bash /usr/local/libexec/ultra-preparar-hora 9>&- >/run/ultra-escritorio/grafito-hora.log 2>&1 &
        for driver in snd_usb_audio snd_hda_codec_realtek snd_hda_codec_hdmi snd_hda_generic; do
            modprobe "$driver" 9>&- || echo "AMARILLO [AUDIO]: no se pudo cargar $driver"
        done
        /usr/bin/bash /usr/local/libexec/ultra-preparar-juegos 9>&- || echo 'AMARILLO [JUEGOS]: home temporal'
        /usr/bin/bash /usr/local/libexec/ultra-preparar-bibliotecas 9>&- || echo 'AMARILLO [BIBLIOTECAS]: revisar carpetas'
        mark_startup storage_audio_modules
        ;;
    qemu)
        grep -qi QEMU /sys/class/dmi/id/sys_vendor || exit 2
        export SEATD_VTBOUND=0
        card=/dev/dri/card0;;
    *) exit 2;;
esac
echo "GRAFITO KMS 0.55 | $profile | $card | BOUNDED"
seatd -u ultra -g ultra -l info 9>&- &
pid=$!
runtime=''
cleanup() {
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    if [[ -S /run/seatd.sock ]]; then echo 'AMARILLO: socket sigue presente'; return 1; fi
    if [[ -n $runtime ]]; then
        if [[ $runtime =~ ^/tmp/grafito-live\.[A-Za-z0-9]{6}$ && -d $runtime && ! -L $runtime ]]; then
            /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/rm -rf --one-file-system -- "$runtime" || echo 'AMARILLO: runtime temporal no eliminado'
        fi
    fi
    echo 'GRAFITO_SEAT_SUPERVISOR_RELEASE_PASS'
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
for i in $(seq 1 50); do [[ -S /run/seatd.sock ]] && break; kill -0 "$pid" || exit 1; sleep .1; done
[[ -S /run/seatd.sock ]] || exit 1
mark_startup seat_ready
probe() {
    /usr/bin/timeout --preserve-status -k 3s "${2:-20s}" /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock "$bin" "$1" "$card" 9>&-
}
if ! probe --seat-modifiers; then echo 'GRAFITO_MODIFIERS_UNVERIFIED'; fi
mark_startup modifiers_diagnostic
probe --seat-test-only
echo 'GRAFITO_KMS_TEST_ONLY_PASS'
mark_startup atomic_diagnostic
if probe --seat-vulkan-test; then
    echo 'GRAFITO_DMA_BRIDGE_PASS'
else
    echo 'GRAFITO_DMA_BRIDGE_UNVERIFIED'
    [[ $profile == qemu ]] || exit 1
fi

mark_startup vulkan_dma_diagnostic
if [[ $profile == qemu ]]; then
    probe --seat-vm-present
    # SIGTERM must unwind the scanout and restore in the same process.
    probe --seat-vm-present 1s
    # D-Bus activation sees the *future* Wayland display; the compositor
    # itself must never inherit an existing graphics display. Exercise the
    # same env split with the real guarded compositor entry point.
    mark_startup launch_qemu
    /usr/bin/timeout --preserve-status -k 3s 20s /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock GRAFITO_BOOT_START_MS="$GRAFITO_BOOT_START_MS" WAYLAND_DISPLAY=grafito-live DISPLAY=:99 /usr/bin/dbus-run-session -- /usr/bin/env -u WAYLAND_DISPLAY -u DISPLAY "$bin" --seat-vm-flip "$card" 9>&-
    echo 'GRAFITO_DBUS_ENV_SPLIT_PASS'
    # Strict asynchronous test cannot silently fall back. It runs only in QEMU.
    /usr/bin/timeout --preserve-status -k 3s 20s /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock "$bin" --seat-vm-flip-event "$card" 9>&-
    echo 'GRAFITO_VM_EVENT_RECOVERY_PASS'
    # Three physical dumb framebuffers in the virtual guest. The producer can
    # prepare the free third slot before retiring the accepted flip event.
    /usr/bin/timeout --preserve-status -k 3s 30s /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock "$bin" --seat-vm-mailbox "$card" 9>&-
    echo 'GRAFITO_VM_MAILBOX_RECOVERY_PASS'
    echo 'GRAFITO_VM_DIRECT_RECOVERY_PASS'
else
    runtime=$(mktemp -d /tmp/grafito-live.XXXXXX)
    chown ultra:ultra "$runtime"
    chmod 700 "$runtime"
    home=$(getent passwd ultra | cut -d: -f6)
    if mountpoint -q /juegos && [[ -d /juegos/usuarios/ultra ]]; then home=/juegos/usuarios/ultra; fi
    # Owner chose 1920x1080 75 Hz. Seed once, subsequently honor any user change.
    /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i HOME="$home" PATH=/usr/bin /usr/bin/bash -c '
        set -eu; umask 077
        d="$HOME/.config"; mkdir -p "$d"
        mark="$d/.grafito-042-display-seeded"
        if [[ ! -e "$mark" ]]; then
            tmp=$(mktemp "$d/.grafito-mode-XXXXXX")
            printf "%s\n" "1920x1080@75" > "$tmp"
            mv -fT "$tmp" "$d/grafito-display-mode"
            touch "$mark"
            echo GRAFITO_DISPLAY_PREFERENCE_SAVED_75
        fi
    ' 9>&- || echo 'AMARILLO [PANTALLA]: no se pudo guardar preferencia inicial'
    # Same bounded audio scheduling limits as established desktop; capabilities stay zero.
    if ulimit -H -r 88 && ulimit -S -r 88 && ulimit -H -e 31 && ulimit -S -e 31 && ulimit -S -R 200000 && ulimit -H -R 200000; then
        echo "GRAFITO_AUDIO_RT_LIMITS rtprio=$(ulimit -r) rttime_us=$(ulimit -R)"
    else
        echo 'AMARILLO [AUDIO-RT]: limits no disponibles'
    fi
    if /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/unshare --user --map-root-user /usr/bin/true; then
        echo 'GRAFITO_USERNS_SANDBOX_PASS'
    else
        echo 'GRAFITO_USERNS_SANDBOX_UNAVAILABLE: usar perfil ultra-raiz no chroot'
    fi
    # Use the versioned session helper; never overwrite ultra-sonido in the stable root.
    audio_helper=$(dirname "$bin")/ultra-sonido
    [[ -f "$audio_helper" && ! -L "$audio_helper" && -x "$audio_helper" ]] || { echo 'ROJO [SONIDO]: falta helper experimental'; exit 2; }
    [[ $(sha256sum "$audio_helper" | cut -d' ' -f1) == 4c6cd48fba15ec9703bb489337689e56aed782c35ea919467ad658d36dcd5a86 ]] || { echo 'ROJO [SONIDO]: SHA helper experimental'; exit 2; }
    if [[ -x "$audio_helper" ]]; then
        /usr/bin/timeout 5s /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/local/bin:/usr/bin HOME="$home" LANG=C.UTF-8 "$audio_helper" preparar 9>&- || echo 'AMARILLO [SONIDO]: se conserva configuracion existente'
    fi
    mark_startup audio_prepared
    if [[ ! -e /tmp/.X11-unix && ! -L /tmp/.X11-unix ]]; then
        install -d -m 1777 -o 0 -g 0 /tmp/.X11-unix
    fi
    client=$(dirname "$bin")/native-editor.py
    [[ -f "$client" && -d "$home" ]] || exit 2
    # Session-scoped font configuration: no system or user font files replaced.
    font_env=()
    fontroot=$(dirname "$bin")
    fontconf="$fontroot/grafito-fonts.conf"
    if [[ -f $fontconf ]]; then
        [[ -f $fontroot/fonts/NotoColorEmoji.ttf ]] || exit 2
        [[ $(sha256sum "$fontroot/fonts/NotoColorEmoji.ttf" | cut -d' ' -f1) == 15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44 ]] || exit 2
        font_env+=("FONTCONFIG_FILE=$fontconf")
        /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/bin HOME="$home" "${font_env[@]}" /usr/bin/fc-match -f 'GRAFITO_EMOJI_FONT family=%{family} file=%{file}\n' 'Noto Color Emoji' 9>&- || echo 'AMARILLO [FUENTES]: fc-match no disponible'
    else
        echo 'AMARILLO [FUENTES]: configuracion de sesion no incluida; se usan fuentes del sistema'
    fi
    wall_env=()
    for name in lumen marea; do
        asset="$fontroot/$name.rgba"
        [[ -f $asset && ! -L $asset ]] || continue
        case $name in
          lumen) hash=1d1c9fc648d6e2b8130dc96467736606b9a23b4909f881c2b71abab9942a2993; key=GRAFITO_WALLPAPER_LUMEN;;
          marea) hash=cadf532c76742b6fd8870d785bf1b1cda9215aafde315ff016124aa8c317c2eb; key=GRAFITO_WALLPAPER_MAREA;;
        esac
        if [[ $(sha256sum "$asset" | cut -d' ' -f1) == "$hash" ]]; then wall_env+=("$key=$asset"); else echo "GRAFITO_WALLPAPER_ASSET_INVALID $name"; fi
    done
    mark_startup assets_prepared
    command=(/usr/bin/bash -c 'if [[ -w /sys/fs/cgroup/ultra-usuario/escritorio/cgroup.procs ]]; then printf "%s\n" "$$" > /sys/fs/cgroup/ultra-usuario/escritorio/cgroup.procs || exit 1; fi; exec "$@"' grafito-limites /usr/bin/setpriv --reuid=ultra --regid=ultra --init-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i PATH=/usr/local/bin:/usr/bin HOME="$home" USER=ultra LOGNAME=ultra LANG=C.UTF-8 LC_TIME=es_PE.UTF-8 TZ=America/Lima XDG_CONFIG_HOME="$home/.config" XDG_CACHE_HOME="$home/.cache" XDG_DATA_HOME="$home/.local/share" XDG_RUNTIME_DIR="$runtime" XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=Grafito XDG_SESSION_DESKTOP=Grafito XCURSOR_THEME=ULTRA-Nucleo XCURSOR_SIZE=28 GTK_THEME=Adwaita:dark "${font_env[@]}" "${wall_env[@]}" WAYLAND_DISPLAY=grafito-live GDK_BACKEND=wayland GRAFITO_BOOT_START_MS="$GRAFITO_BOOT_START_MS" GRAFITO_XWAYLAND_ACCEL=1 GRAFITO_CLIENT="$client" GRAFITO_AUDIO_HELPER="$audio_helper" LIBSEAT_BACKEND=seatd SEATD_SOCK=/run/seatd.sock /usr/bin/dbus-run-session -- /usr/bin/env -u WAYLAND_DISPLAY -u DISPLAY "$bin")
    mark_startup launch_live
    if [[ $profile == metal-session ]]; then
        "${command[@]}" --seat-vulkan-session "$card" 9>&-
    else
        /usr/bin/timeout --preserve-status -k 3s 75s "${command[@]}" --seat-vulkan-wayland "$card" 9>&-
    fi
    echo 'GRAFITO_METAL_WAYLAND_PASS'
fi
