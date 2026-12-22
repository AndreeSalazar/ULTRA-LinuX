# SPDX-License-Identifier: GPL-2.0-only
"""Brave stable for the desktop user. Only complete version directories are visible."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

BASE = Path('/opt/brave')
HOME = Path('/juegos/usuarios/ultra')
ROOT = HOME / '.local/share/ultra/brave'
VERSION = re.compile(r'[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}')
API = 'https://api.github.com/repos/brave/brave-browser/releases/latest'


def key(version):
    return tuple(map(int, version.split('.')))


def current():
    marker = BASE / 'ultra-version'
    version = marker.read_text().strip() if marker.exists() else '0.0.0'
    if not VERSION.fullmatch(version):
        raise ValueError('Versión de la imagen desconocida')
    selected = BASE
    if Path.home() == HOME and ROOT.is_dir() and ROOT.resolve() == ROOT:
        for folder in ROOT.iterdir():
            if not VERSION.fullmatch(folder.name) or key(folder.name) <= key(version):
                continue
            if folder.is_symlink() or not folder.is_dir():
                continue
            binary = folder / 'brave'
            if not binary.is_symlink() and binary.is_file() and os.access(binary, os.X_OK):
                version, selected = folder.name, folder
    return version, selected / 'brave'


def download(url, path, limit):
    subprocess.run(['/usr/bin/curl', '-q', '--fail', '--location', '--proto', '=https',
                    '--proto-redir', '=https', '--connect-timeout', '15', '--max-time', '900',
                    '--retry', '2', '--max-filesize', str(limit), '--progress-bar',
                    '--user-agent', 'ULTRA-LinuX', '--output', str(path), url], check=True)


def update(check_only=False):
    if Path.home() != HOME or ROOT.resolve() != ROOT or not os.path.ismount('/juegos'):
        raise ValueError('Se necesita el perfil persistente de ULTRA')
    if not check_only:
        ROOT.mkdir(mode=0o700, parents=True, exist_ok=True)
        if ROOT.stat().st_dev != HOME.stat().st_dev:
            raise ValueError('El destino está fuera del volumen de usuario')
    with tempfile.TemporaryDirectory(dir='/run/user/1000' if check_only else ROOT) as tmp:
        tmp = Path(tmp)
        metadata = tmp / 'release.json'
        download(API, metadata, 4 * 1024**2)
        release = json.loads(metadata.read_bytes())
        tag = release['tag_name']
        version = tag.removeprefix('v')
        if release['draft'] or release['prerelease'] or tag != 'v'+version or not VERSION.fullmatch(version):
            raise ValueError('La versión publicada no es estable')
        installed, _ = current()
        if key(version) <= key(installed):
            print('Brave ya está actualizado:', installed)
            return
        name = f'brave-browser-{version}-linux-amd64.zip'
        asset, = [a for a in release['assets'] if a['name'] == name]
        url = f'https://github.com/brave/brave-browser/releases/download/{tag}/{name}'
        size = asset['size']
        if (asset['browser_download_url'] != url or not 0 < size <= 512*1024**2
                or not re.fullmatch('sha256:[a-f0-9]{64}', asset['digest'])):
            raise ValueError('Archivo oficial o huella SHA-256 no válidos')
        if check_only:
            print(f'Brave {installed} → {version} ({size/2**20:.1f} MiB). Ejecuta ultra actualizar brave')
            return
        if shutil.disk_usage(ROOT).free < size + 2*1024**3:
            raise ValueError('Se necesitan al menos 2 GiB libres además de la descarga')
        print('Descargando Brave', version, flush=True)
        archive = tmp / name
        download(url, archive, size)
        with archive.open('rb') as stream:
            digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        if archive.stat().st_size != size or 'sha256:'+digest != asset['digest']:
            raise ValueError('La descarga no coincide con la publicación oficial')
        dest = tmp / 'browser'
        dest.mkdir()
        with zipfile.ZipFile(archive) as z:
            if sum(i.file_size for i in z.infolist()) > 1500*1024**2:
                raise ValueError('Archivo descomprimido demasiado grande')
            for entry in z.infolist():
                path = Path(entry.filename)
                mode = entry.external_attr >> 16
                if path.is_absolute() or '..' in path.parts or stat.S_ISLNK(mode):
                    raise ValueError('Ruta inesperada en el ZIP')
                target = Path(z.extract(entry, dest))
                if not entry.is_dir():
                    target.chmod(0o755 if mode & 0o111 else 0o644)
        if not os.access(dest/'brave', os.X_OK) or not (dest/'icudtl.dat').is_file():
            raise ValueError('Faltan componentes de Brave')
        dest.rename(ROOT / version)
        print('Brave', version, 'instalado. Cierra todas sus ventanas y vuelve a abrirlo con Super+B.')


if __name__ == '__main__':
    try:
        if os.geteuid() != 1000:
            raise ValueError('Abre la terminal del escritorio como usuario ultra')
        action, = sys.argv[1:]
        if action == 'actualizar':
            os.umask(0o077)
            with open('/run/user/1000/ultra-brave.lock', 'a') as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                update()
        elif action == 'buscar':
            update(check_only=True)
        elif action == 'ruta':
            print(current()[1])
        elif action == 'estado':
            version = current()[0]
            print('Brave para el próximo inicio:', version if version != '0.0.0' else 'versión de imagen sin identificar')
        else:
            raise ValueError('Acción desconocida')
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, zipfile.BadZipFile) as exc:
        sys.exit(f'Brave: {exc}')
