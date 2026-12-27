#!/usr/bin/env python3
"""Exercise the real Bash menu in a Linux PTY, replacing only its backends."""
import errno
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import time


def main():
    source_path = Path(sys.argv[1])
    source = source_path.read_text()
    launcher_path = Path(sys.argv[2]) if len(sys.argv) > 2 else source_path.with_name("ultra-grafito-experimental")
    launcher_source = launcher_path.read_text()
    with tempfile.TemporaryDirectory(prefix='ultra-menu-') as tmp:
        root = Path(tmp)
        backend = root / 'session'
        backend.write_text('#!/bin/bash\nprintf "BACKEND:%s:%s\\n" "$1" "$2" >> ' + str(root / 'calls') + '\n'
                           '[[ $1 != nvidia ]] || exit 13\n')
        backend.chmod(0o755)
        (root / 'ultima.log').write_text('GL renderer: TEST-RENDERER\n')
        smi = root / 'nvidia-smi'
        smi.write_text('#!/bin/bash\necho TEST-NVIDIA-STATUS\n')
        smi.chmod(0o755)
        grafito = root / 'grafito'
        grafito.write_text('#!/bin/bash\necho BACKEND:grafito >> ' + str(root / 'calls') + '\n')
        grafito.chmod(0o755)
        version = root / 'version'; version.write_text('0.50\n')
        bundle = root / 'experimental-bundle'; bundle.mkdir()
        experimental_version = bundle / 'version'; experimental_version.write_text('0.51\n')
        binary = bundle / 'grafito-kms-lab'; binary.write_text('fixture'); binary.chmod(0o755)
        supervisor = bundle / 'seat-supervisor.sh'
        supervisor.write_text('#!/bin/bash\n'
                              '[[ $1 == "' + str(binary) + '" && $2 == metal-session ]] || exit 91\n'
                              'printf "BACKEND:experimental:%s\\n" "$2" >> "' + str(root / 'calls') + '"\n'
                              'if [[ -f "' + str(root / 'experimental-fallo') + '" ]]; then exit 17; fi\n')
        experimental = root / 'experimental-launcher'
        experimental.write_text(launcher_source.replace('/usr/local/libexec/grafito-experimental', str(bundle)))
        experimental.chmod(0o755)
        subprocess.run(['bash', '-n', str(experimental)], check=True)
        identity_layout = 'leer_hyprland()' in source
        pkgdb = root / 'pkgdb'; pkgdb.mkdir()
        pkg = pkgdb / 'hyprland-0.57.0-3'; pkg.mkdir()
        desc = pkg / 'desc'
        desc.write_text('%NAME%\nhyprland\n\n%VERSION%\n0.57.0-3\n')
        menu = root / 'menu'
        menu.write_text(source.replace('/usr/local/libexec/ultra-sesion', str(backend)).replace('/usr/local/libexec/ultra-grafito-sesion',str(grafito))
                       .replace('/run/ultra-escritorio', tmp).replace('/var/lib/pacman/local', str(pkgdb))
                        .replace('/usr/bin/nvidia-smi', str(smi)).replace('/usr/local/libexec/grafito/version',str(version))
                       .replace('/usr/local/libexec/grafito-experimental/version',str(experimental_version))
                       .replace('/usr/local/libexec/ultra-grafito-experimental',str(experimental)))
        subprocess.run(['bash', '-n', str(menu)], check=True)
        direct = subprocess.run(['bash', str(menu)], capture_output=True)
        assert direct.returncode == 2 and b'consola' in direct.stdout

        reminder = b'Escribe e (E en minuscula) y pulsa Enter'
        def drain(master, data):
            # A terminated Linux PTY can report EIO instead of EOF.
            while select.select([master], [], [], 0.05)[0]:
                try:
                    chunk = os.read(master, 65536)
                except OSError as e:
                    if e.errno != errno.EIO:
                        raise
                    break
                if not chunk:
                    break
                data.extend(chunk)
        def exercise(keys, expected, unexpected=()):
            (root / 'calls').write_text('')
            master, slave = pty.openpty()
            process = subprocess.Popen(['bash', str(menu)], stdin=slave, stdout=slave,
                                       stderr=slave, start_new_session=True)
            os.close(slave)
            data = bytearray()

            def until(marker):
                end = time.monotonic() + 5
                start = len(data)
                while marker not in data[start:]:
                    if time.monotonic() > end:
                        raise AssertionError(f'Missing {marker!r}: {data!r}')
                    if select.select([master], [], [], 0.1)[0]:
                        data.extend(os.read(master, 65536))

            try:
                until(b'Al cerrar')
                for key, marker in keys:
                    os.write(master, key)
                    until(marker)
                os.write(master, b'q')
                assert process.wait(timeout=5) == 0
                drain(master, data)
                assert reminder in data, data
                if identity_layout:
                    assert b'GRAFITO' in data and b'HYPRLAND - Onix' in data, data
                    assert b'1 Estable 0.50 | 9 Experimental' in data, data
                    assert b'Paquete ' in data and b'2 Diario | 8 Rescate' in data, data
                    if desc.exists():
                        assert b'Hyprland NVIDIA [0.57.0-3]' in data, data
                    else:
                        assert b'Hyprland NVIDIA [desconocida]' in data, data
                else:
                    assert b'1 Grafito Estable | 9 Experimental | 2 Hyprland rescate' in data, data
                for marker in expected:
                    assert marker in data + (root / 'calls').read_bytes(), (marker, data)
                for marker in unexpected:
                    assert marker not in data + (root / 'calls').read_bytes(), (marker, data)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait()
                os.close(master)

        exercise([(b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:grafito',b'Grafito Estable [0.50]',b'Grafito Experimental [0.51]',b'CENTRO DE ESCRITORIO'], [b'BACKEND:experimental'])
        exercise([(b'\x1b[B', b'Al cerrar'), (b'\r', b'codigo 13'),
                  (b'x', b'Al cerrar'), (b'\x1b[B', b'Al cerrar'),
                  (b'\r', b'codigo 0'), (b'x', b'Al cerrar'),
                  (b'4', b'Al cerrar'), (b'\r', b'TEST-RENDERER'),
                  (b'x', b'Al cerrar'), (b'5', b'Al cerrar'),
                  (b'\r', b'TEST-NVIDIA-STATUS'), (b'x', b'Al cerrar')],
                 [b'BACKEND:nvidia:--hyprland', b'BACKEND:software:ultra-terminal'])
        exercise([(b'\x1b[A', b'Al cerrar'), (b'\x1b[A', b'Al cerrar'), (b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:auto:--hyprland'])
        # Actual experimental launcher runs with stdin on a PTY, stdout/stderr redirected by the menu.
        exercise([(b'9', b'Al cerrar'), (b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:experimental:metal-session', b'Grafito Experimental [0.51]'], [b'BACKEND:grafito'])
        exercise([(b'\x1b[A', b'Al cerrar'), (b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:experimental:metal-session'], [b'BACKEND:grafito'])
        exercise([(b'9', b'Al cerrar'), (b'\x1b[B', b'Al cerrar'), (b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:grafito'], [b'BACKEND:experimental'])
        # A failed experimental launch never silently starts stable; the selector defaults to stable.
        (root / 'experimental-fallo').touch()
        exercise([(b'9', b'Al cerrar'), (b'\r', b'codigo 17'), (b'x', b'Al cerrar'),
                  (b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:experimental:metal-session', b'BACKEND:grafito'])
        report=(root / 'informe-gpu-fallo.txt').read_text()
        assert 'canal=experimental' in report and 'salida=17' in report
        assert 'fallo_preservado=1' in report
        (root / 'experimental-fallo').unlink()
        # Both Grafito branches must exit the menu on an existing controlled
        # power marker instead of starting another session. No system action.
        for selection, launcher in ((b'9', supervisor), (b'1', grafito)):
            old = launcher.read_text()
            launcher.write_text(old + '\nprintf "apagar\\n" > "' + str(root / 'power-action') + '"\n')
            master, slave = pty.openpty()
            proc = subprocess.Popen(['bash', str(menu)], stdin=slave, stdout=slave, stderr=slave, start_new_session=True)
            os.close(slave)
            data = bytearray()
            try:
                deadline = time.monotonic() + 5
                while b'Al cerrar' not in data:
                    assert time.monotonic() < deadline, data
                    if select.select([master], [], [], 0.05)[0]:
                        data.extend(os.read(master, 65536))
                os.write(master, selection + b'\r')
                assert proc.wait(timeout=5) == 0
                assert (root / 'power-action').read_text().strip() == 'apagar'
                assert (root / 'informe-gpu.txt').is_file()
                (root / 'power-action').unlink()
                drain(master, data)
            finally:
                if proc.poll() is None:
                    proc.kill(); proc.wait()
                os.close(master)
                launcher.write_text(old)
        print('GRAFITO_MENU_POWER_EXIT_PASS stable_and_experimental=true')
        exercise([(b'9', b'Al cerrar'), (b'\r', b'codigo 0'),(b'x',b'Al cerrar')],[b'BACKEND:experimental'])
        assert (root / 'informe-gpu-fallo.txt').read_text()==report, "A successful session overwrote the failure report"
        # No bundle/version means the option is visible but unavailable; no backend can be invoked.
        experimental_version.unlink()
        exercise([(b'9', b'Al cerrar'), (b'\r', b'no instalado. Usa la opcion 1'),
                  (b'x', b'Al cerrar')], [b'Grafito Experimental [no instalado]'], [b'BACKEND:experimental', b'BACKEND:grafito'])
        experimental_version.write_text('0.51\n')
        if identity_layout:
            desc.unlink()
            exercise([], [b'Paquete desconocida', b'Grafito Estable [0.50]'])
            print('ULTRA_HYPRLAND_IDENTITY_PTY_PASS independent_versions=true')
        # Direct launcher rejects non-PTY invocation and arbitrary arguments.
        direct = subprocess.run(['bash', str(experimental)], stdin=subprocess.DEVNULL, capture_output=True)
        assert direct.returncode == 2
        def rejected(args=()):
            master, slave = pty.openpty()
            try:
                p = subprocess.run(['bash', str(experimental), *args], stdin=slave,
                                   capture_output=True, timeout=5)
                assert p.returncode == 2, (p.returncode, p.stdout, p.stderr)
            finally:
                os.close(master); os.close(slave)
        rejected(('/tmp/untrusted',))
        experimental_version.unlink()
        experimental_version.symlink_to(version)
        rejected()
        # Explicit exit remains option six; Escape exits without invoking a backend.
        for key in (b'\x1b', b'6\r'):
            master, slave = pty.openpty()
            process = subprocess.Popen(['bash', str(menu)], stdin=slave, stdout=slave,
                                       stderr=slave)
            os.close(slave)
            try:
                assert select.select([master], [], [], 5)[0]
                data = bytearray(os.read(master, 65536))
                os.write(master, key)
                assert process.wait(timeout=5) == 0
                drain(master, data)
                assert reminder in data, data
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait()
                os.close(master)
        print('VERDE: PTY real; flechas, Enter, numeros, Esc, Q, modos, fallo y diagnosticos. GRAFITO_DUAL_CHANNEL_PTY_PASS')
        print('VERDE: estable=0.50 experimental=0.51; 1-8 intactos, 9 nuevo; launcher real con stdout redirigido; ausencia, argumento extra y enlace simbolico rechazados.')


if __name__ == '__main__':
    main()
