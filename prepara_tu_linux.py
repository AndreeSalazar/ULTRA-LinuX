#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Chequeo desde Windows y preparación opcional desde el escritorio ULTRA."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tempfile

GAMES = {"230410": ("Warframe", "Warframe.x64.exe"),
         "570": ("Dota 2", "game/bin/win64/dota2.exe")}
OLD = "Espacio para Linux"
WINDOWS_ID = "D8BAB58CBAB567A0"
IMAGE = "sistema-7.3.0-rc7-pc-g32c52ec87d62.erofs"
SHA256 = "8c5647c4981e2f1cdac0fc3e2046ec7f93cb85e1a1bfd056755078743daa19cb"


def inspect_game(library, app, read):
    apps = library / "steamapps"
    state = read(apps / f"appmanifest_{app}.acf").get("AppState")
    if not isinstance(state, dict) or state.get("appid") != app:
        raise ValueError("manifiesto incorrecto")
    folder = state.get("installdir")
    if not isinstance(folder, str) or folder in ("", ".", "..") or re.search(r"[/\\:]", folder):
        raise ValueError("directorio inválido")
    if not int(str(state.get("StateFlags", 0))) & 4:
        raise ValueError("Steam no marca la instalación como completa")
    if not (apps / "common" / folder / GAMES[app][1]).is_file():
        raise ValueError("falta el ejecutable de Windows")
    return state.get("buildid", "?")


def session(report):
    def field(key):
        match = re.search(r"^" + key + r"=(.*)$", report, re.M)
        return match[1].strip() if match else "sin dato"

    print("Última sesión registrada", field("fecha_local"), "| salida", field("salida"))
    for line in report.splitlines():
        if line.startswith(("ROJO ", "AMARILLO Bibliotecas", "VERDE [PERSONAL]", "VERDE    Disco")):
            print(line[:200])
    block = report.partition("[REGISTRO DE BIBLIOTECAS STEAM")[2].split("\n[", 1)[0]
    registered = True
    for name, _ in GAMES.values():
        found = any(line.strip() == name for line in block.splitlines())
        registered &= found
        print(name, "en el registro de ULTRA" if found else "sin evidencia de registro")
    if re.search(r"^PROCESO .* nombre=Warframe\.x64\.ex", report, re.M):
        print("Se observó Warframe en ejecución.")
    print("El informe no confirma el botón Jugar ni la integridad de los juegos.")
    return registered and field("salida") == "0"


def windows():
    read = runpy.run_path(str(Path(__file__).resolve().parent /
                              "src/rootfs/bin/ultra-bibliotecas.py"))["read_vdf"]
    drives = [Path(f"{c}:/") for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ" if Path(f"{c}:/").is_dir()]
    candidates = [p for p in drives if (p / "EFI/ULTRA/ULTRA-PC.EFI").is_file()]
    print("Unidades visibles", *(str(p) for p in drives))
    ok = False
    if len(candidates) == 1:
        base = candidates[0] / "ULTRA"
        print("Sistema PC", base)
        image = base / IMAGE
        if image.is_file():
            with image.open("rb") as stream:
                ok = hashlib.file_digest(stream, "sha256").hexdigest() == SHA256
        print("Imagen PC verificada" if ok else "Revisar versión o huella de la imagen PC")
        report = base / "informe" / ("gpu-" + Path(IMAGE).stem[8:] + ".txt")
        if report.is_file():
            if image.exists() and report.stat().st_mtime < image.stat().st_mtime:
                print("El informe es anterior a la imagen instalada.")
                ok = False
            ok = session(report.read_text(encoding="utf-8", errors="replace")) and ok
        else:
            print("Falta el informe de la sesión PC.")
            ok = False
    else:
        print("No se identificó una única unidad ULTRA PC.")
    library = Path(os.environ["ProgramFiles(x86)"]) / "Steam"
    for app, (name, _) in GAMES.items():
        try:
            print(name, "en Windows, versión", inspect_game(library, app, read))
        except (ValueError, OSError) as exc:
            print(name, exc)
            ok = False
    print("En ULTRA, con Steam cerrado, ejecuta en la terminal:")
    print("python -I /personal/ultra/prepara_tu_linux.py --preparar")
    return ok


def obsolete(item, catalog, volumes):
    if (item["uuid"], item["relative"], item["kind"]) != (WINDOWS_ID, OLD, "folder"):
        return False
    root = volumes / WINDOWS_ID
    if not any(v.get("uuid") == WINDOWS_ID and v.get("path") == str(root)
               and v.get("status") == "lectura" for v in catalog["volumes"]):
        return False
    if not (root / "Program Files (x86)/Steam/steamapps").is_dir():
        return False
    try:
        (root / OLD).lstat()
    except FileNotFoundError:
        return True
    return False


def indexed(data, library, app):
    return any(isinstance(row, dict) and row.get("path") == str(library)
               and isinstance(row.get("apps"), dict) and app in row["apps"]
               for row in data["libraryfolders"].values())


def linux(api, apply):
    selections = api["user_config"]()
    catalog = api["read_json"](api["CATALOG"])
    home = api["HOME"]
    root = home / ".local/share/Steam"
    indexes = [root / sub / "libraryfolders.vdf" for sub in ("config", "steamapps")]
    active = []
    for item in catalog["folders"]:
        if item["status"] != "activa":
            print("Pendiente", item["relative"], item["status"])
        elif item["kind"] == "steam":
            path = api["TARGETS"] / api["selection"](item)["id"]
            if str(path) == item["path"] and os.path.ismount(path):
                active.append(path)
    if not active:
        print("Falta montar Steam. Abre Super+J y revisa Discos y carpetas.")
        return False
    stale = {s["id"] for s in selections if obsolete(s, catalog, api["VOLUMES"])}
    if apply:
        if api["steam_is_running"]():
            print("Sal de Steam por completo y vuelve a ejecutar el asistente.")
            return False
        backup = Path(tempfile.mkdtemp(prefix="prepara-linux-", dir=home))
        print("Copia de configuración", backup)
        previous = [p.with_name(p.name + ".ultra-anterior") for p in indexes]
        for path in [api["CONFIG"], *indexes, *previous]:
            if path.is_symlink() or (path.exists() and not path.is_file()):
                raise ValueError(f"Revisar ruta redirigida o especial {path}")
            if path.exists():
                shutil.copyfile(path, backup / (path.parent.name + "-" + path.name))
        if not api["register_steam"]():
            return False
        if stale:
            original = api["read_json"](api["CONFIG"])
            saved = api["read_json"](backup / (api["CONFIG"].parent.name + "-" + api["CONFIG"].name))
            if original != saved or [api["selection"](s) for s in original] != selections:
                raise ValueError("La selección cambió, vuelve a comprobarla.")
            api["atomic_json"](api["CONFIG"], [s for s in original if api["selection"](s)["id"] not in stale])
            print("Se quitó la referencia antigua a Espacio para Linux. Se reflejará al reiniciar.")
    records = [api["read_vdf"](p) for p in indexes]
    ok = True
    for app, (name, _) in GAMES.items():
        for library in active:
            try:
                version = inspect_game(library, app, api["read_vdf"])
            except (ValueError, OSError) as exc:
                print(name, library, exc)
                continue
            if all(indexed(record, library, app) for record in records):
                print(name, "versión", version, "en ambos índices de Steam")
                break
        else:
            print(name, "pendiente de registro o de archivos.")
            ok = False
    if ok:
        print("Abre Steam desde Super+J y comprueba si aparece Jugar.")
    return ok


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--preparar", action="store_true",
                        help="En ULTRA, respaldar ajustes, registrar Steam y quitar la referencia antigua si falta.")
    args = parser.parse_args()
    if os.name == "nt":
        if args.preparar:
            parser.error("La preparación requiere el escritorio de ULTRA.")
        return windows()
    return linux(runpy.run_path("/usr/local/libexec/ultra-bibliotecas.py"), args.preparar)


if __name__ == "__main__":
    try:
        raise SystemExit(0 if main() else 1)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError) as error:
        print("Revisar:", error)
        raise SystemExit(1)
