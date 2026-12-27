# Grafito 0.56 Experimental instalado

27 diciembre 2026. Eddi autorizó instalar para probar. Artefacto base de código ca8e2ed (lote P). Imagen EROFS 2,960,785,408 bytes, SHA256 688eab4dd7b96aec0b429730ad3f5bfd0c21350947a36674b7854137514ea748.

- 27 archivos explícitos (editor, recursos, binario, supervisor derivado con SHA exacto, versión y menú). fsck.erofs y SHA de la imagen que se arrancó. 168,886 entradas no permitidas comparadas, 29 entradas permitidas incluidas rutas de directorios; contenido, metadata, xattrs, hardlinks. Boot real QEMU kernel ULTRA 7.3.0-rc7, menú 0.50/0.56/rescate, carga ELF ldd sin faltantes, KMS_INSPECT_OK con virtio_gpu. No prueba de la RTX ni de juego físico.
- Preflight A: FAT32 Healthy/OK; verificación SHA 0.55 y respaldo C, estable 0.50 y EFI. ULTRA_E_DUAL_056_INSTALL_PASS con SHA posterior exacto. No cambios en datos.ext4, EFI, imagen genérica ni daily.sh. El respaldo de 0.55 es build/ultra-e-menu-20261226-142048/sistema-pc.erofs SHA 3ea56c0cb5f7deb614ecc0d19e3daa367d7e57b76aaaff7e9b24534a280277f4; estable y rescate se preservaron. No activar triple buffer ni bypass físico (bancos test-only).
- E / opción 9 Experimental; 1 Estable; 2 Hyprland rescate. Pendiente probar METAL 0.56: arranque, interacción Brave, captura/clipboard, audio, juego y cadencia, comparar carga equivalente; no prometer FPS ni temperatura.

[Evidencia](../evidencias/grafito-056-2026-12-27/instalacion/).
