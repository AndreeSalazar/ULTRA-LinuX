#!/usr/bin/env bash
# Private guest only: test real WirePlumber volume without playing audio.
set -euo pipefail
self="$(readlink -f "$0")"
if [[ "${1:-}" != --private ]]; then
    [[ "$(id -u)" == 0 ]] || { echo 'GRAFITO_AUDIO_PIPEWIRE_SKIP require guest root'; exit 77; }
    # Do not run accidentally on physical metal. A deliberate VM-only opt-in
    # is required AND virtualization evidence must be present.
    [[ "${GRAFITO_AUDIO_FIXTURE_VM:-}" == 1 ]] || { echo 'GRAFITO_AUDIO_PIPEWIRE_SKIP no VM opt-in'; exit 77; }
    product="$(cat /sys/class/dmi/id/product_name /sys/class/dmi/id/sys_vendor 2>/dev/null || true)"
    [[ "$product" == *QEMU* || "$product" == *KVM* || "$product" == *Bochs* ]] || {
        echo 'GRAFITO_AUDIO_PIPEWIRE_SKIP not QEMU/KVM'; exit 77;
    }
    # QEMU audio fixture must not expose any playback hardware.
    if compgen -G '/dev/snd/pcm*' >/dev/null; then
        echo 'GRAFITO_AUDIO_PIPEWIRE_SKIP hardware PCM present'; exit 77
    fi
    for binary in setpriv dbus-run-session pipewire pipewire-pulse wireplumber pw-dump wpctl pactl python3 timeout; do
        command -v "$binary" >/dev/null || { echo "GRAFITO_AUDIO_PIPEWIRE_SKIP missing $binary"; exit 77; }
    done
    helper="${GRAFITO_AUDIO_HELPER:-/usr/local/bin/ultra-sonido}"
    [[ -r "$helper" ]] || { echo 'GRAFITO_AUDIO_PIPEWIRE_SKIP no helper'; exit 77; }
    work="$(mktemp -d /tmp/grafito-audio-fixture.XXXXXXXX)"
    trap 'rm -rf -- "$work"' EXIT
    mkdir -m700 "$work/home" "$work/runtime"
    chown -R 1000:1000 "$work"
    timeout 75s setpriv --reuid=1000 --regid=1000 --clear-groups --no-new-privs \
        env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/runtime" LANG=C.UTF-8 PATH=/usr/local/bin:/usr/bin:/bin \
        GRAFITO_AUDIO_HELPER="$helper" GRAFITO_AUDIO_UI_TEST="${GRAFITO_AUDIO_UI_TEST:-0}" dbus-run-session -- bash "$self" --private
    exit
fi
[[ "$(id -u)" == 1000 && "${HOME:-}" == /tmp/grafito-audio-fixture.*/home && "${XDG_RUNTIME_DIR:-}" == /tmp/grafito-audio-fixture.*/runtime ]] || exit 77
# Disable hardware discovery; there is no PCM anyway. This is a fresh private
# runtime, not the user's real sound server. No stream is played.
mkdir -p "$HOME/.config/wireplumber/wireplumber.conf.d"
cat > "$HOME/.config/wireplumber/wireplumber.conf.d/90-fixture.conf" <<'EOF'
wireplumber.profiles = {
  main = {
    monitor.alsa = disabled
    monitor.bluez = disabled
    monitor.v4l2 = disabled
    monitor.libcamera = disabled
  }
}
EOF
pids=()
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    for pid in "${pids[@]}"; do wait "$pid" 2>/dev/null || true; done
}
trap cleanup EXIT
pipewire >"$HOME/pipewire.log" 2>&1 & pids+=("$!")
for _ in {1..50}; do [[ -S "$XDG_RUNTIME_DIR/pipewire-0" ]] && break; sleep .1; done
[[ -S "$XDG_RUNTIME_DIR/pipewire-0" ]] || { cat "$HOME/pipewire.log"; exit 1; }
wireplumber >"$HOME/wireplumber.log" 2>&1 & pids+=("$!")
pipewire-pulse >"$HOME/pulse.log" 2>&1 & pids+=("$!")
for _ in {1..50}; do timeout 1s pactl info >/dev/null 2>&1 && break; sleep .1; done
timeout 3s pactl load-module module-null-sink sink_name=grafito_test sink_properties=device.description=Grafito_Test_Null >/dev/null
for _ in {1..30}; do
    id="$(timeout 3s pw-dump | python3 -c 'import json,sys; nodes=json.load(sys.stdin); print(next((n["id"] for n in nodes if (n.get("info",{}).get("props") or {}).get("node.name")=="grafito_test" and (n.get("info",{}).get("props") or {}).get("media.class")=="Audio/Sink"),""))')"
    [[ -n "$id" ]] && break
    sleep .1
done
[[ -n "$id" ]] || { cat "$HOME/wireplumber.log" "$HOME/pulse.log"; exit 1; }
selected=0
for _ in {1..25}; do
    if timeout 3s wpctl set-default "$id" >/dev/null 2>&1; then selected=1; break; fi
    sleep .15
done
[[ "$selected" == 1 ]] || { echo "GRAFITO_AUDIO_PIPEWIRE_FAIL: null node not selectable"; exit 1; }
export FIXTURE_ID="$id"
python3 - <<'PY'
import json,os,subprocess,time
helper=os.environ["GRAFITO_AUDIO_HELPER"]
def run(*args, check=True):
    return subprocess.run([helper,*args],capture_output=True,text=True,timeout=25,check=check)
def state():
    return json.loads(run("audio-estado").stdout)
for _ in range(10):
    s=state()
    if s.get("disponible") and s.get("seleccionado")=="grafito_test":break
    time.sleep(.1)
else:raise AssertionError(s)
node=next(n for n in s["salidas"] if n["name"]=="grafito_test")
assert all(n["name"]=="grafito_test" for n in s["salidas"]),s
assert node["serial"] is not None,s
args=("audio-nivel","salida",str(node["id"]),node["serial"])
def volume(*action):
    return json.loads(run(*args,*action).stdout)
assert run(*args,"valor","500",check=False).returncode != 0
assert abs(volume("valor","70")["volumen"]-70)<1
assert abs(volume("valor","500","amplificar")["volumen"]-500)<1
run("maestro","subir")
assert abs(volume("estado")["volumen"]-500)<1
assert volume("silencio")["silencio"] is True
assert volume("silencio")["silencio"] is False
run("maestro","valor","70")
assert abs(volume("estado")["volumen"]-70)<1
print("GRAFITO_AUDIO_PIPEWIRE_PASS real_null_sink=true manual_500=true master_cap=true mute=true no_playback=true",flush=True)
PY

# Optional GTK capture of the real isolated null sink, after restoring 70%.
if [[ "${GRAFITO_AUDIO_UI_TEST:-0}" == 1 ]]; then
    env PIPEWIRE_RUNTIME_DIR="$XDG_RUNTIME_DIR" GRAFITO_TEST_CLIENT_DIR=/tmp GRAFITO_REAL_CLIENT_TEST=1 GRAFITO_TEST_SETTINGS_PAGE=audio GRAFITO_TEST_SETTINGS_STYLE=eclipse GRAFITO_TEST_SETTINGS_PNG=/tmp/grafito-settings-audio.png /tmp/grafito-native-tests --ignored --exact vulkan_bridge::native_gtk_editor_input --nocapture --test-threads=1
    test -s /tmp/grafito-settings-audio.png
    echo GRAFITO_AUDIO_UI_ATLAS_CAPTURE_PASS
fi
