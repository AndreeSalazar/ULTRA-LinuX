# ULTRA/PATCH 2.8.1-u1

GNU patch independently built in ULTRA's disposable workshop, not a pacman alias and not a reimplementation of GNU patch. The previous image has no /usr/bin/patch. GNU patch 2.8.1 fixes a critical out-of-tree file creation issue; use the corrected version: https://lists.gnu.org/archive/html/bug-patch/2026-10/msg00014.html.

Source SHA-256 matches the maintainer release announcement. PGP signature verified with the refreshed public key pinned to fingerprint 259B3792B3D6D319212CC4DCD5BF9FEB0313653A (old GNU keyring flagged expiry; refreshed key resolved it). Build using ULTRA-owned Make 4.4.1, transitional compiler and base dependencies glibc and attr (provides libattr.so.1). No network inside QEMU and no physical disks or GPU attached.

- 49 upstream tests: 46 passed, 1 skipped, 2 expected failures, 0 unexpected failures/errors.
- 20 real signed Bash 5.3 patches applied with fuzz=0, patchlevel=20. No installation or edits to active system.
- UPKG 279147 bytes, four files, SHA b89a313705613b3dc03e3076ce118ff57d58e67293331e8e679465e250d8c08a.
- Laboratory signed repository generation 4: seven authenticated candidates, five exact borrowed dependencies in the combined compression+patch plan. Old generation 3 retained.
- Rust verified and staged exact UPKG as unprivileged UID 1000 in a new QEMU directory; executed patch --version = 2.8.1. Original /usr/bin/patch remains absent.

Source and recipes: src/paquetes-rust/recipes/patch-2.8.1.sh, scripts/construir_patch_qemu.py, scripts/probar_patch_upkg_qemu.py. A new lab package, not a production activation. Next Bash candidate must use this corrected packaged patch rather than bootstrap 2.8.
