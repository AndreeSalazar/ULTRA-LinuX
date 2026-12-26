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
    source = Path(sys.argv[1]).read_text()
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
        version = root / 'version'; version.write_text('0.49\n')
        menu = root / 'menu'
        menu.write_text(source.replace('/usr/local/libexec/ultra-sesion', str(backend)).replace('/usr/local/libexec/ultra-grafito-sesion',str(grafito))
                       .replace('/run/ultra-escritorio', tmp)
                       .replace('/usr/bin/nvidia-smi', str(smi)).replace('/usr/local/libexec/grafito/version',str(version)))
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
        def exercise(keys, expected):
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
                assert b'1 Grafito principal | 2 Hyprland rescate' in data, data
                for marker in expected:
                    assert marker in data + (root / 'calls').read_bytes(), (marker, data)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait()
                os.close(master)

        exercise([(b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:grafito',b'Grafito Vulkan / Wayland [0.49]',b'CENTRO DE ESCRITORIO'])
        exercise([(b'\x1b[B', b'Al cerrar'), (b'\r', b'codigo 13'),
                  (b'x', b'Al cerrar'), (b'\x1b[B', b'Al cerrar'),
                  (b'\r', b'codigo 0'), (b'x', b'Al cerrar'),
                  (b'4', b'Al cerrar'), (b'\r', b'TEST-RENDERER'),
                  (b'x', b'Al cerrar'), (b'5', b'Al cerrar'),
                  (b'\r', b'TEST-NVIDIA-STATUS'), (b'x', b'Al cerrar')],
                 [b'BACKEND:nvidia:--hyprland', b'BACKEND:software:ultra-terminal'])
        exercise([(b'\x1b[A', b'Al cerrar'), (b'\r', b'codigo 0'), (b'x', b'Al cerrar')], [b'BACKEND:auto:--hyprland'])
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
        print('VERDE: PTY real; flechas, Enter, numeros, Esc, Q, modos, fallo y diagnosticos.')


if __name__ == '__main__':
    main()
