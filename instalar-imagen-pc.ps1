# SPDX-License-Identifier: GPL-2.0-only
# Sustituye solo la imagen EROFS del perfil PC. El kernel y los datos existentes se verifican.
param(
    [Parameter(Mandatory)][string]$Imagen,
    [ValidateSet('BMO','BMO-X2')][string]$Etiqueta='BMO',
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$SistemaAnterior,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$Kernel,
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9._+-]+-pc-[a-zA-Z0-9._+-]+$')][string]$VersionKernel
)
$ErrorActionPreference = 'Stop'
$volumen = [IO.DriveInfo]::new('A')
if ($volumen.DriveFormat -ne 'FAT32' -or $volumen.VolumeLabel -ne $Etiqueta) {
    throw "A: no es la unidad FAT32 $Etiqueta esperada."
}
$imagenNueva = Get-Item -LiteralPath $Imagen
$directorio = Get-Item -LiteralPath 'A:\ULTRA'
if ($directorio.LinkType -or $imagenNueva.LinkType -or $imagenNueva.PSIsContainer -or
    $imagenNueva.Length -le 0 -or $imagenNueva.Length -ge 4GB -or
    $volumen.AvailableFreeSpace -lt $imagenNueva.Length) {
    throw 'Verifica las rutas y el espacio de la imagen antes de instalar.'
}
$destino = Join-Path $directorio.FullName "sistema-$VersionKernel.erofs"
$datos = 'A:\ULTRA\datos.ext4'
$efi = 'A:\EFI\ULTRA\ULTRA-PC.EFI'
function Hash([string]$Ruta) {
    $archivo = Get-Item -LiteralPath $Ruta
    if ($archivo.LinkType -or $archivo.PSIsContainer) { throw "Ruta inesperada $Ruta" }
    (Get-FileHash -LiteralPath $Ruta -Algorithm SHA256).Hash
}
if ((Hash $imagenNueva.FullName) -ne $Sha256 -or (Hash $destino) -ne $SistemaAnterior -or (Hash $efi) -ne $Kernel) {
    throw 'La imagen, el sistema anterior o el kernel no coinciden con la entrega comprobada.'
}
$datosAntes = Hash $datos
$respaldo = Join-Path $PSScriptRoot "build/actualizacion-pc/respaldo-$SistemaAnterior.erofs"
if (-not (Test-Path -LiteralPath $respaldo)) { Copy-Item -LiteralPath $destino -Destination $respaldo }
if ((Hash $respaldo) -ne $SistemaAnterior) { throw 'La copia de recuperación no coincide.' }
$temporal = Join-Path $directorio.FullName ('.sistema-' + [guid]::NewGuid().ToString('N') + '.tmp')
function Publicar([string]$Origen, [string]$Esperado) {
    Copy-Item -LiteralPath $Origen -Destination $temporal
    $flujo = [IO.File]::Open($temporal, 'Open', 'ReadWrite', 'None')
    try { $flujo.Flush($true) } finally { $flujo.Dispose() }
    if ((Hash $temporal) -ne $Esperado) { throw 'La copia en BMO tiene un hash inesperado.' }
    [IO.File]::Move($temporal, $destino, $true)
}
$publicada = $false
try {
    Publicar $imagenNueva.FullName $Sha256
    $publicada = $true
    if ((Hash $destino) -ne $Sha256 -or (Hash $datos) -ne $datosAntes -or (Hash $efi) -ne $Kernel) {
        throw 'La comprobación posterior detectó un cambio inesperado.'
    }
} catch {
    if ($publicada) {
        Publicar $respaldo $SistemaAnterior
        Write-Warning 'Se restauró la imagen anterior del perfil PC.'
    }
    throw
} finally {
    if (Test-Path -LiteralPath $temporal) { Remove-Item -LiteralPath $temporal }
}
[pscustomobject]@{
    Sistema = $destino
    SHA256 = $Sha256
    KernelSHA256 = $Kernel
    DatosSHA256 = $datosAntes
    Recuperacion = $respaldo
} | ConvertTo-Json
