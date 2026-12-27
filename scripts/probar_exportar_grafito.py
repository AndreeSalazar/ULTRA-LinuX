#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Exercise only the existing export function using synthetic paths, never power-off."""
from pathlib import Path
import tempfile
import subprocess

def main():
    root = Path(__file__).resolve().parents[1]
    src = (root / 'src/rootfs/bin/ultra-escritorio').read_text()
    a = src.index('exportar_informe() {')
    b = src.index('\n}\n', a) + 2
    fn = src[a:b]
    with tempfile.TemporaryDirectory(prefix='ultra-exportar-') as d:
        root = Path(d)
        logs, dest = root / 'run', root / 'informe'
        logs.mkdir()
        dest.mkdir()
        mounts = root / 'mounts'
        mounts.write_text('none /bmo vfat rw 0 0\n')
        fixture = (fn.replace('/arch/run/ultra-escritorio', str(logs))
                    .replace('/bmo/ULTRA/informe', str(dest))
                    .replace('/proc/mounts', str(mounts)))
        release = subprocess.check_output(['uname', '-r'], text=True).strip()
        for canal in ['estable', 'experimental', '../../invalid']:
            text = f'modo=nvidia\ncompositor=grafito\ncanal={canal}\nsalida=0\n\nGRAFITO_FRAME_WINDOW flips=5\n'
            (logs / 'informe-gpu.txt').write_text(text)
            subprocess.run(['sh', '-c', 'sync() { :; }\n' + fixture + '\nexportar_informe'], check=True)
            if canal in ('estable', 'experimental'):
                assert (dest / f'gpu-{release}-nvidia-grafito-{canal}.txt').read_text() == text
            else:
                assert len(list(dest.iterdir())) == 3
        print('ULTRA_GRAFITO_CHANNEL_EXPORT_PASS stable=true experimental=true invalid_rejected=true')

if __name__ == '__main__':
    main()
