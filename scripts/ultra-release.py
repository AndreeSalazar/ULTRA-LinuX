#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Prepare, fetch and verify signed ULTRA system release bundles.

The updater only stages verified files. Installing them requires the separate
A/B boot transaction, which is intentionally not implemented by this tool.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tarfile
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any


PRODUCT = "ULTRA-LinuX"
REPOSITORY = "AndreeSalazar/ULTRA-LinuX"
SCHEMA = "ultra.release.v1"
MANIFEST = "ultra-release.json"
SIGNATURE = MANIFEST + ".sig"
INSTALL_FILES = {"bzImage-tiny64", "sistema-a.erofs"}
RELEASE_FILES = (
    "bzImage-tiny64",
    "sistema-a.erofs",
    "kernelrelease.txt",
    "sistema-paquetes.txt",
    "guardianes.txt",
    "source-info.json",
    "source-bundle.tar.gz",
)
HEX256 = re.compile(r"^[0-9a-f]{64}$")
COMMIT = re.compile(r"^[0-9a-f]{40,64}$")
SAFE_NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._+-]*$")
SAFE_VERSION = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._+-]{0,99}$")


class ReleaseError(Exception):
    """An actionable release workflow error."""


def fail(message: str) -> None:
    raise ReleaseError(message)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def parse_json(path: Path) -> dict[str, Any]:
    def no_duplicates(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for key, value in pairs:
            if key in result:
                fail(f"JSON con campo duplicado: {key}")
            result[key] = value
        return result

    try:
        value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=no_duplicates)
    except (OSError, UnicodeError, json.JSONDecodeError) as exc:
        fail(f"no se pudo leer JSON {path}: {exc}")
    if not isinstance(value, dict):
        fail(f"se esperaba un objeto JSON en {path}")
    return value


def run_openssl(openssl: str, args: list[str]) -> None:
    try:
        result = subprocess.run(
            [openssl, *args], check=False, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        fail(f"no se pudo ejecutar OpenSSL: {exc}")
    if result.returncode != 0:
        detail = (result.stderr or result.stdout).strip()
        fail(f"OpenSSL rechazo la operacion{': ' + detail if detail else ''}")


def verify_signature(manifest: Path, signature: Path, public_key: Path, openssl: str) -> None:
    if not public_key.is_file():
        fail(f"falta la clave publica de confianza: {public_key}")
    if not manifest.is_file() or not signature.is_file():
        fail("faltan el manifiesto firmado o su firma")
    if manifest.stat().st_size > 1024 * 1024 or signature.stat().st_size != 64:
        fail("tamano inesperado del manifiesto o de la firma Ed25519")
    run_openssl(openssl, [
        "pkeyutl", "-verify", "-pubin", "-inkey", str(public_key),
        "-rawin", "-in", str(manifest), "-sigfile", str(signature),
    ])


def validate_manifest(value: dict[str, Any], *, release_tag: str | None = None) -> list[dict[str, Any]]:
    if value.get("schema") != SCHEMA or value.get("product") != PRODUCT:
        fail("el manifiesto no corresponde a este formato ni a ULTRA-LinuX")
    if value.get("repository") != REPOSITORY:
        fail("el manifiesto no identifica el repositorio oficial configurado")
    version = value.get("version")
    if not isinstance(version, str) or not SAFE_VERSION.fullmatch(version):
        fail("version ausente o con formato inseguro")
    if release_tag is not None and version != release_tag:
        fail("la etiqueta de GitHub no coincide con la version firmada")
    if value.get("channel") not in ("stable", "testing"):
        fail("canal de version desconocido")
    if value.get("profile") not in ("generico", "pc"):
        fail("perfil de sistema desconocido")
    if not isinstance(value.get("kernel_release"), str) or not SAFE_NAME.fullmatch(value["kernel_release"]):
        fail("falta la version del kernel")
    try:
        dt.datetime.fromisoformat(value["created_utc"].replace("Z", "+00:00"))
    except (KeyError, AttributeError, ValueError):
        fail("fecha de publicacion ausente o invalida")

    source = value.get("source")
    if not isinstance(source, dict) or not COMMIT.fullmatch(str(source.get("commit", ""))):
        fail("commit de las fuentes ausente o invalido")
    if source.get("dirty") is not False:
        fail("la version oficial debe proceder de un arbol de fuentes limpio")

    assets = value.get("assets")
    if not isinstance(assets, list) or not assets:
        fail("el manifiesto no contiene archivos")
    names: set[str] = set()
    install_names: set[str] = set()
    for asset in assets:
        if not isinstance(asset, dict):
            fail("entrada de archivo invalida en el manifiesto")
        name = asset.get("name")
        if not isinstance(name, str) or not SAFE_NAME.fullmatch(name) or name in (".", ".."):
            fail("nombre de archivo inseguro en el manifiesto")
        if name in names:
            fail(f"archivo duplicado en el manifiesto: {name}")
        names.add(name)
        if not isinstance(asset.get("size"), int) or isinstance(asset.get("size"), bool) or asset["size"] <= 0:
            fail(f"tamano invalido para {name}")
        if not isinstance(asset.get("sha256"), str) or not HEX256.fullmatch(asset["sha256"]):
            fail(f"SHA-256 invalido para {name}")
        if not isinstance(asset.get("install"), bool):
            fail(f"falta el uso declarado para {name}")
        if asset.get("role") not in ("kernel", "system", "metadata", "sources"):
            fail(f"tipo de archivo desconocido para {name}")
        if asset["install"]:
            expected_role = "kernel" if name == "bzImage-tiny64" else "system"
            if asset["role"] != expected_role:
                fail(f"tipo de archivo no coincide para {name}")
            install_names.add(name)
    if install_names != INSTALL_FILES:
        fail("el manifiesto debe incluir kernel e imagen de sistema como archivos instalables")
    if not {"kernelrelease.txt", "sistema-paquetes.txt", "guardianes.txt", "source-info.json", "source-bundle.tar.gz"}.issubset(names):
        fail("faltan datos de procedencia o revision del sistema")
    source_assets = [asset for asset in assets if asset["name"] == "source-bundle.tar.gz"]
    if len(source_assets) != 1 or source.get("bundle_sha256") != source_assets[0]["sha256"]:
        fail("la huella del codigo fuente no coincide con sus archivos")
    return assets


def verify_files(
    manifest: Path,
    signature: Path,
    public_key: Path,
    directory: Path,
    openssl: str,
    *,
    install_only: bool = False,
    release_tag: str | None = None,
) -> dict[str, Any]:
    verify_signature(manifest, signature, public_key, openssl)
    value = parse_json(manifest)
    assets = validate_manifest(value, release_tag=release_tag)
    for asset in assets:
        if install_only and not asset["install"]:
            continue
        path = directory / asset["name"]
        if path.is_symlink() or not path.is_file():
            fail(f"falta el archivo firmado: {asset['name']}")
        if path.stat().st_size != asset["size"] or sha256(path) != asset["sha256"]:
            fail(f"el archivo no coincide con la firma/hash publicado: {asset['name']}")
    return value


def sums_for(directory: Path, required: tuple[str, ...]) -> None:
    sums_path = directory / "SHA256SUMS"
    if not sums_path.is_file():
        fail(f"falta el inventario SHA256SUMS en {directory}")
    entries: dict[str, str] = {}
    for line in sums_path.read_text(encoding="utf-8").splitlines():
        match = re.fullmatch(r"([0-9a-fA-F]{64})  (.+)", line)
        if not match:
            fail("formato desconocido en SHA256SUMS")
        name = Path(match.group(2)).name
        if name in entries:
            fail(f"nombre duplicado en SHA256SUMS: {name}")
        entries[name] = match.group(1).lower()
    for name in required:
        path = directory / name
        if path.is_symlink() or not path.is_file():
            fail(f"falta un artefacto necesario para publicar: {name}")
        if entries.get(name) != sha256(path):
            fail(f"el artefacto no coincide con SHA256SUMS: {name}")


def command_prepare(args: argparse.Namespace) -> None:
    artifacts = args.artifacts.resolve()
    output = args.output.resolve()
    private_key = args.signing_key.resolve()
    repository_root = Path(__file__).resolve().parents[1]
    if private_key == repository_root or repository_root in private_key.parents:
        fail("la clave privada debe guardarse fuera del repositorio ULTRA-LinuX")
    if not private_key.is_file():
        fail(f"no existe la clave privada indicada: {private_key}")
    if artifacts.name != args.profile:
        fail(f"el directorio {artifacts.name} no coincide con el perfil {args.profile}")
    if not SAFE_VERSION.fullmatch(args.version):
        fail("usa una etiqueta simple, por ejemplo v1.0.0")
    if args.channel == "stable" and re.search(r"(?i)(-rc\d*|alpha|beta|preview)", args.version):
        fail("una version candidata no se puede publicar en el canal estable")

    sums_for(artifacts, RELEASE_FILES)
    source_info = parse_json(artifacts / "source-info.json")
    if source_info.get("local_only") is True:
        fail("imagen personal con fuentes privadas de SUPER GRAFO: no publicar este paquete")
    commit = source_info.get("source_commit")
    dirty = source_info.get("dirty_worktree")
    if source_info.get("schema_version") != 1 or not isinstance(commit, str) or not COMMIT.fullmatch(commit) or dirty is not False:
        fail("la compilacion no tiene fuentes limpias con un commit identificable")
    try:
        captured = dt.datetime.fromisoformat(source_info["captured_utc"].replace("Z", "+00:00"))
        if captured.tzinfo is None:
            raise ValueError("falta zona horaria")
    except (KeyError, AttributeError, ValueError):
        fail("la procedencia no contiene una fecha UTC valida")
    try:
        with tarfile.open(artifacts / "source-bundle.tar.gz", "r:gz") as archive:
            members = [member for member in archive.getmembers() if member.name == "build/revision-fuentes.json"]
            if len(members) != 1 or not members[0].isfile():
                fail("el paquete de fuentes no contiene su registro de procedencia")
            source_member = archive.extractfile(members[0])
            if source_member is None or json.loads(source_member.read(16385).decode("utf-8")) != source_info:
                fail("el registro de procedencia no coincide con el paquete de fuentes")
    except (OSError, tarfile.TarError, UnicodeError, json.JSONDecodeError) as exc:
        fail(f"no se pudo validar el paquete de fuentes: {exc}")
    if args.profile not in ("generico", "pc"):
        fail("solo se publican imagenes generico o pc")
    kernel_release = (artifacts / "kernelrelease.txt").read_text(encoding="utf-8").strip()
    if not kernel_release or any(ch.isspace() for ch in kernel_release):
        fail("kernelrelease.txt esta vacio o tiene formato invalido")
    if args.channel == "stable" and re.search(r"(?i)-rc\d*", kernel_release):
        fail("no se puede llamar estable a una imagen construida con un kernel -rc")

    if output.exists():
        fail(f"la carpeta de salida ya existe; no se sobrescribe: {output}")
    output.parent.mkdir(parents=True, exist_ok=True)
    staging = Path(tempfile.mkdtemp(prefix=".ultra-prepare-", dir=output.parent))
    try:
        for name in RELEASE_FILES:
            shutil.copyfile(artifacts / name, staging / name)

        assets = []
        for name in RELEASE_FILES:
            file = staging / name
            role = (
                "kernel" if name == "bzImage-tiny64" else
                "system" if name == "sistema-a.erofs" else
                "sources" if name == "source-bundle.tar.gz" else
                "metadata"
            )
            assets.append({
                "name": name,
                "role": role,
                "size": file.stat().st_size,
                "sha256": sha256(file),
                "install": name in INSTALL_FILES,
            })
        manifest_value = {
            "schema": SCHEMA,
            "product": PRODUCT,
            "repository": REPOSITORY,
            "version": args.version,
            "channel": args.channel,
            "profile": args.profile,
            "created_utc": dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
            "kernel_release": kernel_release,
            "source": {
                "commit": commit,
                "dirty": dirty,
                "bundle_sha256": sha256(staging / "source-bundle.tar.gz"),
            },
            "assets": assets,
        }
        manifest_bytes = (json.dumps(manifest_value, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode("utf-8")
        manifest_path = staging / MANIFEST
        signature_path = staging / SIGNATURE
        manifest_path.write_bytes(manifest_bytes)
        run_openssl(args.openssl, [
            "pkeyutl", "-sign", "-rawin", "-inkey", str(private_key),
            "-in", str(manifest_path), "-out", str(signature_path),
        ])
        with tempfile.TemporaryDirectory(prefix="ultra-pubkey-") as temporary:
            public_key = Path(temporary) / "release-public.pem"
            run_openssl(args.openssl, ["pkey", "-in", str(private_key), "-pubout", "-out", str(public_key)])
            verify_files(manifest_path, signature_path, public_key, staging, args.openssl)
        os.replace(staging, output)
    except Exception:
        shutil.rmtree(staging, ignore_errors=True)
        raise
    print(f"Listo para publicar: {output}")
    print(f"Version firmada: {args.version} ({args.profile}, {args.channel})")
    print("Sube los archivos de esta carpeta como assets de un GitHub Release; este comando no publica nada.")


def github_json(url: str) -> Any:
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json",
        "X-GitHub-Api-Version": "2022-11-28",
        "User-Agent": "ULTRA-LinuX-release-client",
    })
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            data = response.read(8 * 1024 * 1024 + 1)
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        fail(f"no se pudo consultar el canal oficial: {exc}")
    if len(data) > 8 * 1024 * 1024:
        fail("la respuesta del canal excede el limite permitido")
    try:
        value = json.loads(data.decode("utf-8"))
    except (UnicodeError, json.JSONDecodeError) as exc:
        fail(f"GitHub devolvio datos invalidos: {exc}")
    return value


def fetch_asset(url: str, destination: Path, expected_size: int | None = None) -> None:
    request = urllib.request.Request(url, headers={
        "Accept": "application/octet-stream",
        "User-Agent": "ULTRA-LinuX-release-client",
    })
    count = 0
    try:
        with urllib.request.urlopen(request, timeout=60) as response, destination.open("xb") as out:
            while True:
                block = response.read(1024 * 1024)
                if not block:
                    break
                count += len(block)
                if expected_size is not None and count > expected_size:
                    fail(f"descarga mayor a la anunciada: {destination.name}")
                out.write(block)
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        fail(f"descarga incompleta de {destination.name}: {exc}")
    if expected_size is not None and count != expected_size:
        fail(f"tamano descargado incorrecto para {destination.name}")


def release_assets(release: dict[str, Any]) -> dict[str, dict[str, Any]]:
    by_name = release_assets(release)
    return by_name


def control_asset(item: dict[str, Any], name: str, destination: Path) -> None:
    url = item.get("browser_download_url")
    size = item.get("size")
    if not isinstance(url, str) or not url.startswith(f"https://github.com/{REPOSITORY}/releases/download/"):
        fail(f"URL de descarga inesperada para {name}")
    if not isinstance(size, int) or isinstance(size, bool):
        fail(f"GitHub no anuncio el tamano de {name}")
    if name == MANIFEST and not 1 <= size <= 1024 * 1024:
        fail("el manifiesto publicado tiene un tamano fuera de rango")
    if name == SIGNATURE and size != 64:
        fail("la firma Ed25519 publicada debe ocupar 64 bytes")
    fetch_asset(url, destination, size)


def select_latest_release(args: argparse.Namespace) -> tuple[dict[str, Any], bytes, bytes]:
    releases = github_json("https://api.github.com/repos/" + REPOSITORY + "/releases?per_page=100")
    if not isinstance(releases, list):
        fail("respuesta inesperada al consultar el historial de versiones")
    key = args.public_key.resolve()
    for release in releases:
        if not isinstance(release, dict) or release.get("draft") is True:
            continue
        if args.channel == "stable" and release.get("prerelease") is True:
            continue
        if args.channel == "testing" and release.get("prerelease") is not True:
            continue
        tag = release.get("tag_name")
        if not isinstance(tag, str) or not SAFE_VERSION.fullmatch(tag):
            continue
        by_name = release_assets(release)
        if MANIFEST not in by_name and SIGNATURE not in by_name:
            continue
        if MANIFEST not in by_name or SIGNATURE not in by_name:
            fail(f"el release {tag} publica solo una parte de la firma")
        with tempfile.TemporaryDirectory(prefix="ultra-release-index-") as temporary:
            temp = Path(temporary)
            control_asset(by_name[MANIFEST], MANIFEST, temp / MANIFEST)
            control_asset(by_name[SIGNATURE], SIGNATURE, temp / SIGNATURE)
            verify_signature(temp / MANIFEST, temp / SIGNATURE, key, args.openssl)
            manifest = parse_json(temp / MANIFEST)
            validate_manifest(manifest, release_tag=tag)
            if manifest.get("profile") == args.profile and manifest.get("channel") == args.channel:
                return release, (temp / MANIFEST).read_bytes(), (temp / SIGNATURE).read_bytes()
    fail(f"no hay una version firmada {args.channel} para el perfil {args.profile}")


def command_fetch(args: argparse.Namespace) -> None:
    control_data: tuple[bytes, bytes] | None = None
    if args.version:
        if not SAFE_VERSION.fullmatch(args.version):
            fail("etiqueta de version invalida")
        endpoint = "https://api.github.com/repos/" + REPOSITORY + "/releases/tags/" + urllib.parse.quote(args.version, safe="")
        release = github_json(endpoint)
        if not isinstance(release, dict):
            fail("respuesta inesperada del canal de versiones")
    else:
        release, manifest_bytes, signature_bytes = select_latest_release(args)
        control_data = (manifest_bytes, signature_bytes)
    if not isinstance(release, dict):
        fail("respuesta inesperada del canal de versiones")
    tag = release.get("tag_name")
    if not isinstance(tag, str) or not SAFE_VERSION.fullmatch(tag):
        fail("la version del canal no tiene una etiqueta valida")
    if release.get("draft") is True:
        fail("el canal devolvio un borrador sin publicar")
    if args.channel == "stable" and release.get("prerelease") is True:
        fail("el canal estable no acepta versiones preliminares")
    if args.channel == "testing" and release.get("prerelease") is not True:
        fail("el canal de pruebas requiere una version marcada como preliminar")
    by_name = release_assets(release)
    for name in (MANIFEST, SIGNATURE):
        if name not in by_name:
            fail(f"la version oficial todavia no publica {name}")
    manifest_size = by_name[MANIFEST].get("size")
    signature_size = by_name[SIGNATURE].get("size")
    if not isinstance(manifest_size, int) or isinstance(manifest_size, bool) or not 1 <= manifest_size <= 1024 * 1024:
        fail("el manifiesto publicado tiene un tamano fuera de rango")
    if signature_size != 64:
        fail("la firma Ed25519 publicada debe ocupar 64 bytes")

    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    stage_name = f"ultra-{tag}-{args.profile or 'release'}"
    stage_dir = output / stage_name
    if not SAFE_NAME.fullmatch(stage_name) or stage_dir.is_symlink():
        fail(f"la carpeta de destino no es valida: {stage_dir}")
    temp = Path(tempfile.mkdtemp(prefix=".ultra-release-", dir=output))
    try:
        if control_data is not None:
            (temp / MANIFEST).write_bytes(control_data[0])
            (temp / SIGNATURE).write_bytes(control_data[1])
        else:
            control_asset(by_name[MANIFEST], MANIFEST, temp / MANIFEST)
            control_asset(by_name[SIGNATURE], SIGNATURE, temp / SIGNATURE)
        verify_signature(temp / MANIFEST, temp / SIGNATURE, args.public_key.resolve(), args.openssl)
        manifest = parse_json(temp / MANIFEST)
        assets = validate_manifest(manifest, release_tag=tag)
        if manifest.get("profile") != args.profile:
            fail(f"la version publicada es para {manifest.get('profile')}, no para {args.profile}")
        if manifest.get("channel") != args.channel:
            fail("el canal de GitHub no coincide con el canal firmado")
        if stage_dir.exists():
            existing = verify_files(
                stage_dir / MANIFEST, stage_dir / SIGNATURE, args.public_key.resolve(),
                stage_dir, args.openssl, install_only=True, release_tag=tag,
            )
            if existing.get("profile") != args.profile or existing.get("channel") != args.channel:
                fail("la carpeta existente pertenece a otro perfil/canal")
            shutil.rmtree(temp, ignore_errors=True)
            print(f"La version ya esta descargada y verificada: {stage_dir}")
            print("No se instalo ni se escribio ningun disco; falta aplicar con una ranura A/B recuperable.")
            return
        needed = [asset for asset in assets if asset["install"]]
        required_bytes = sum(asset["size"] for asset in needed)
        if shutil.disk_usage(output).free < required_bytes + 32 * 1024 * 1024:
            fail("no hay espacio libre suficiente para descargar la version completa")
        for asset in needed:
            item = by_name.get(asset["name"])
            if item is None:
                fail(f"falta el asset firmado en GitHub: {asset['name']}")
            url = item.get("browser_download_url")
            if not isinstance(url, str) or not url.startswith(f"https://github.com/{REPOSITORY}/releases/download/"):
                fail(f"URL de descarga inesperada para {asset['name']}")
            if item.get("size") != asset["size"]:
                fail(f"el tamano anunciado por GitHub no coincide para {asset['name']}")
            fetch_asset(url, temp / asset["name"], asset["size"])
        verify_files(temp / MANIFEST, temp / SIGNATURE, args.public_key.resolve(), temp, args.openssl, install_only=True, release_tag=tag)
        if stage_dir.exists() or stage_dir.is_symlink():
            fail(f"la carpeta de destino aparecio durante la descarga: {stage_dir}")
        os.replace(temp, stage_dir)
    except Exception:
        shutil.rmtree(temp, ignore_errors=True)
        raise
    print(f"Descarga oficial verificada y preparada en: {stage_dir}")
    print("No se instalo ni se escribio ningun disco; falta aplicar con una ranura A/B recuperable.")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Canal de versiones firmadas de ULTRA-LinuX")
    subparsers = parser.add_subparsers(dest="command", required=True)

    prepare = subparsers.add_parser("prepare", help="prepara y firma un paquete para publicar")
    prepare.add_argument("--artifacts", type=Path, required=True, help="directorio build/generico o build/pc")
    prepare.add_argument("--version", required=True, help="etiqueta GitHub, por ejemplo v1.0.0")
    prepare.add_argument("--channel", choices=("stable", "testing"), default="stable")
    prepare.add_argument("--profile", choices=("generico", "pc"), required=True)
    prepare.add_argument("--signing-key", type=Path, required=True, help="clave Ed25519 privada guardada fuera del repositorio")
    prepare.add_argument("--output", type=Path, required=True, help="carpeta vacia para los assets del release")
    prepare.add_argument("--openssl", default="openssl")
    prepare.set_defaults(func=command_prepare)

    verify = subparsers.add_parser("verify", help="verifica firma y archivos descargados localmente")
    verify.add_argument("--directory", type=Path, required=True)
    verify.add_argument("--public-key", type=Path, required=True, help="clave publica oficial fijada por el dueño")
    verify.add_argument("--openssl", default="openssl")
    verify.add_argument("--install-only", action="store_true", help="verifica kernel y sistema, aunque falten metadatos opcionales")
    verify.set_defaults(func=command_verify)

    fetch = subparsers.add_parser("fetch", help="descarga y valida el ultimo release firmado")
    fetch.add_argument("--profile", choices=("generico", "pc"), required=True)
    fetch.add_argument("--channel", choices=("stable", "testing"), default="stable")
    fetch.add_argument("--version", help="etiqueta concreta; por omision usa el ultimo release")
    fetch.add_argument("--public-key", type=Path, required=True, help="clave publica oficial fijada por el dueño")
    fetch.add_argument("--output", type=Path, required=True, help="carpeta local de staging")
    fetch.add_argument("--openssl", default="openssl")
    fetch.set_defaults(func=command_fetch)
    return parser


def command_verify(args: argparse.Namespace) -> None:
    directory = args.directory.resolve()
    value = verify_files(
        directory / MANIFEST, directory / SIGNATURE, args.public_key.resolve(),
        directory, args.openssl, install_only=args.install_only,
    )
    print(f"Firma y archivos correctos: {value['version']} ({value['profile']}, {value['channel']})")


def main() -> int:
    try:
        args = build_parser().parse_args()
        args.func(args)
        return 0
    except ReleaseError as exc:
        print(f"ROJO: {exc}", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        print("AMARILLO: operacion cancelada", file=sys.stderr)
        return 130


if __name__ == "__main__":
    raise SystemExit(main())
