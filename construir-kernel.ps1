# SPDX-License-Identifier: GPL-2.0-only
param([ValidateSet('Compilar','Estado','Descargar','Ver','VerDisco')][string]$Accion='Estado',
      [ValidateSet('produccion','vigia','generico','pc')][string]$Perfil='produccion')
# Each profile keeps its own build tree and artifacts, so switching never rebuilds the other.
$dirs=@{produccion='tiny64-baseline';vigia='tiny64-vigia';generico='x86_64-generico';pc='x86_64-pc'}
$local=@{produccion='baseline';vigia='vigia';generico='generico';pc='pc'}
$ErrorActionPreference='Stop'
$project=$PSScriptRoot
$key=Join-Path $project 'vm/builder_ed25519'
# ssh splits option values on spaces, and this folder name has one: use a relative path.
Set-Location -LiteralPath $project
$known='UserKnownHostsFile=vm/known_hosts'
# Reject an absent workshop before SSH: build failure is not a compiler failure.
if($Accion -notin @('Ver','VerDisco')){
    $running=$false
    $record=Join-Path $project 'vm/session.json'
    if(Test-Path -LiteralPath $record){
        try{
            $session=Get-Content -LiteralPath $record -Raw | ConvertFrom-Json
            $process=Get-Process -Id ([int]$session.QEMU) -ErrorAction SilentlyContinue
            $running=($null -ne $process -and $process.ProcessName -eq 'qemu-system-x86_64')
        }catch{$running=$false}
    }
    if(-not $running){
        Write-Host 'AMARILLO [TALLER-APAGADO]: QEMU no esta ejecutando el taller. No se intento SSH ni compilacion.' -ForegroundColor Yellow
        Write-Host 'Primero: .\preparar-entorno.ps1 -Accion Iniciar'
        Write-Host 'Si WHPX falla: activar SVM en BIOS, guardar y reiniciar Windows para completar HypervisorPlatform.'
        exit 2
    }
    $client=[Net.Sockets.TcpClient]::new()
    try{$connection=$client.ConnectAsync('127.0.0.1',12222);$ready=$connection.Wait(1500) -and $client.Connected}catch{$ready=$false}finally{$client.Dispose()}
    if(-not $ready){
        Write-Host 'AMARILLO [SSH-NO-LISTO]: el taller existe, pero su acceso local aun no responde. Espera a que termine de arrancar y vuelve a Estado.' -ForegroundColor Yellow
        exit 2
    }
}
function Invoke-Guest([string]$Command){
    & ssh.exe -i $key -p 12222 -o BatchMode=yes -o ConnectTimeout=30 -o KexAlgorithms=curve25519-sha256 -o $known builder@127.0.0.1 $Command
    if($LASTEXITCODE -ne 0){throw 'ROJO: la operacion Linux fallo; revisar su motivo antes de avanzar.'}
}
if($Accion -eq 'Compilar'){
    Invoke-Guest 'mkdir -p /home/builder/linux-reconstruido/lab && rm -rf /home/builder/linux-reconstruido/lab/rootfs /home/builder/linux-reconstruido/lab/guardian /home/builder/linux-reconstruido/lab/caja'
    # BusyBox comes from the official Arch repository; the build rejects it if not static.
    Invoke-Guest 'pacman -Q busybox >/dev/null 2>&1 || sudo pacman -S --noconfirm --needed busybox'
    # erofs-utils builds the read-only system partition of the generic disk.
    Invoke-Guest 'pacman -Q erofs-utils >/dev/null 2>&1 || sudo pacman -S --noconfirm --needed erofs-utils'
    Invoke-Guest 'command -v clang >/dev/null && command -v bwrap >/dev/null || sudo pacman -S --noconfirm --needed clang bubblewrap'
    # Preserve the repository layout too: the real-source reviewer and Cargo
    # must not read an older src/ tree while the kernel uses the fresh lab/ copy.
    $sourceList=Join-Path $project 'build/revision-fuentes-lista.txt'
    $sourceArchive=Join-Path $project 'build/revision-fuentes.tar.gz'
    New-Item -ItemType Directory -Force (Split-Path $sourceList) | Out-Null
    $sourceInfoPath=Join-Path $project 'build/revision-fuentes.json'
    $sourceCommit=(& git rev-parse HEAD).Trim()
    if($LASTEXITCODE -ne 0 -or $sourceCommit -notmatch '^[0-9a-f]{40,64}$'){throw 'ROJO: no se pudo identificar el commit de las fuentes.'}
    $sourceChanges=@(& git status --porcelain --untracked-files=all -- src scripts Museo docs/museo-ub.json)
    if($LASTEXITCODE -ne 0){throw 'ROJO: no se pudo revisar el estado de las fuentes.'}
    $graphFiles=@()
    $graphCommit=$null
    if($Perfil -in @('generico','pc')){
        $graphFiles=@(& python -B scripts/importar-super-grafo.py --lista)
        if($LASTEXITCODE -ne 0 -or $graphFiles.Count -eq 0){throw 'ROJO: importar una revisión local de SUPER GRAFO antes de compilar'}
        $graphCommit=(Get-Content -LiteralPath 'src/apps/.super-grafo-import.json' -Raw | ConvertFrom-Json).commit
    }
    $sourceInfo=[ordered]@{schema_version=1;source_commit=$sourceCommit;dirty_worktree=($sourceChanges.Count -ne 0);captured_utc=[DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'");local_only=($graphFiles.Count -gt 0);super_grafo_commit=$graphCommit}
    $sourceInfoJson=($sourceInfo | ConvertTo-Json -Compress)+"`n"
    [IO.File]::WriteAllText($sourceInfoPath,$sourceInfoJson,(New-Object Text.UTF8Encoding $false))
    # Museo/ and docs/museo-ub.json: the folder core's tests compare its rules with them.
    $sourceNames=@(& git ls-files --cached --others --exclude-standard -- src scripts Museo docs/museo-ub.json | Sort-Object -Unique)
    if($LASTEXITCODE -ne 0 -or $sourceNames.Count -eq 0){throw 'ROJO: inventario de fuentes vacio'}
    $sourceNames=@($sourceNames+$graphFiles+'build/revision-fuentes.json' | Sort-Object -Unique)
    [IO.File]::WriteAllLines($sourceList,$sourceNames,(New-Object Text.UTF8Encoding $false))
    & tar.exe -czf $sourceArchive -C $project -T $sourceList
    if($LASTEXITCODE -ne 0){throw 'ROJO: no se pudo empaquetar el arbol de fuentes'}
    & scp.exe -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known $sourceArchive 'builder@127.0.0.1:/var/tmp/revision-fuentes.tar.gz'
    if($LASTEXITCODE -ne 0){throw 'ROJO: transferencia del arbol de fuentes incompleta'}
    # -m: extraction time as mtime. Windows checkouts keep old dates, and Cargo would
    # otherwise reuse a cached test binary built from an older include_str! file.
    Invoke-Guest 'cd /home/builder/linux-reconstruido && mkdir -p lab/rootfs build && old=$(mktemp -d build/prev-apps.XXXXXX) && if [ -d src/apps ]; then mv src/apps "$old/apps"; fi && if [ -d CASM ]; then mv CASM "$old/CASM"; fi && tar xzmf /var/tmp/revision-fuentes.tar.gz -C /home/builder/linux-reconstruido'
    Invoke-Guest ('mkdir -p /home/builder/linux-reconstruido/artifacts/'+$Perfil+' && cp /var/tmp/revision-fuentes.tar.gz /home/builder/linux-reconstruido/artifacts/'+$Perfil+'/source-bundle.tar.gz && cp /home/builder/linux-reconstruido/build/revision-fuentes.json /home/builder/linux-reconstruido/artifacts/'+$Perfil+'/source-info.json')
    # Every installer the build calls from lab/ comes from this tree, never from a
    # copy left over in the workshop by an earlier manual transfer.
    Invoke-Guest 'cd /home/builder/linux-reconstruido && cp -f scripts/instalar-*.sh scripts/*.py lab/'
    & scp.exe -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known (Join-Path $project 'src/init.c') (Join-Path $project 'src/apagado.c') (Join-Path $project 'src/init.h') (Join-Path $project 'src/modopciones.h') (Join-Path $project 'src/particiones.c') (Join-Path $project 'src/hardware.c') (Join-Path $project 'src/tarjeta.c') (Join-Path $project 'src/efi.c') (Join-Path $project 'src/perfil.c') (Join-Path $project 'src/logo.c') (Join-Path $project 'src/sistema.c') (Join-Path $project 'scripts/build-baseline.sh') (Join-Path $project 'scripts/guardianes.sh') 'builder@127.0.0.1:/home/builder/linux-reconstruido/lab/'
    if($LASTEXITCODE -ne 0){throw 'ROJO: transferencia de fuentes incompleta.'}
    & scp.exe -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known (Join-Path $project 'src/efi-order.h') 'builder@127.0.0.1:/home/builder/linux-reconstruido/lab/'
    if($LASTEXITCODE -ne 0){throw 'ROJO: falta la cabecera del decodificador EFI'}
    & scp.exe -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known (Join-Path $project 'scripts/auditar-elf-produccion.py') (Join-Path $project 'scripts/inspeccionar-custodia-hex.py') (Join-Path $project 'scripts/inspeccionar-asm-hex.py') 'builder@127.0.0.1:/home/builder/linux-reconstruido/lab/'
    if($LASTEXITCODE -ne 0){throw 'ROJO: falta el auditor ELF de produccion.'}
    & scp.exe -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known (Join-Path $project 'src/raiz.c') (Join-Path $project 'src/red.c') (Join-Path $project 'src/recursos.c') (Join-Path $project 'scripts/instalar-brave.sh') (Join-Path $project 'scripts/instalar-heroic.sh') 'builder@127.0.0.1:/home/builder/linux-reconstruido/lab/'
    if($LASTEXITCODE -ne 0){throw 'ROJO: preparacion Brave incompleta.'}
    & scp.exe -r -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known (Join-Path $project 'src/rootfs') (Join-Path $project 'src/guardian') (Join-Path $project 'src/caja') 'builder@127.0.0.1:/home/builder/linux-reconstruido/lab/'
    if($LASTEXITCODE -ne 0){throw 'ROJO: transferencia del rootfs incompleta.'}
    Invoke-Guest ('if systemctl is-active --quiet linux-reconstruido-build; then echo "La compilacion ya esta en curso"; else sudo systemctl reset-failed linux-reconstruido-build 2>/dev/null || true; sudo systemd-run --collect --unit=linux-reconstruido-build --uid=builder --setenv=HOME=/home/builder /bin/bash /home/builder/linux-reconstruido/lab/build-baseline.sh '+$Perfil+'; fi')
}elseif($Accion -eq 'Estado'){
    Invoke-Guest ('systemctl show linux-reconstruido-build -p ActiveState -p SubState -p ExecMainStatus; if test -f /home/builder/linux-reconstruido/build/'+$dirs[$Perfil]+'/build.log; then tail -n 20 /home/builder/linux-reconstruido/build/'+$dirs[$Perfil]+'/build.log; else echo "AMARILLO [CACHE-LIMPIA]: no hay arbol de compilacion local en el taller; fuentes y artefactos finales conservados"; fi')
}elseif($Accion -eq 'Descargar'){
    # Name the reason: a build still running is not a failed build.
    $ready=& ssh.exe -i $key -p 12222 -o BatchMode=yes -o ConnectTimeout=30 -o KexAlgorithms=curve25519-sha256 -o $known builder@127.0.0.1 ('if test -f /home/builder/linux-reconstruido/artifacts/'+$Perfil+'/build-complete; then echo listo; elif systemctl is-active --quiet linux-reconstruido-build; then echo compilando; elif test -f /home/builder/linux-reconstruido/artifacts/'+$Perfil+'/compilacion-limpiada.json; then echo limpio; else echo falta; fi')
    if($ready -eq 'limpio'){
        Write-Host 'AMARILLO [CACHE-LIMPIA]: discos de prueba retirados tras la instalacion. Usa los artefactos locales conservados o vuelve a Compilar.' -ForegroundColor Yellow
        exit 2
    }
    if($ready -eq 'compilando'){
        Write-Host "AMARILLO [COMPILANDO]: el kernel $Perfil todavia se esta compilando; no se descarga un kernel a medias." -ForegroundColor Yellow
        Write-Host "Vuelve a mirar con: .\construir-kernel.ps1 -Accion Estado -Perfil $Perfil"
        exit 2
    }
    if($ready -ne 'listo'){throw "ROJO [SIN-KERNEL]: no hay kernel $Perfil completo; la ultima compilacion fallo o no se lanzo. Revisar con -Accion Estado -Perfil $Perfil."}
    $out=Join-Path $project ('build/'+$local[$Perfil])
    New-Item -ItemType Directory -Force $out | Out-Null
    $files=@('bzImage-tiny64','tiny64.config','kernelrelease.txt','guardianes.txt','SHA256SUMS','elf-produccion.tar.gz','source-info.json')
    if($Perfil -in @('generico','pc')){$files+=@('modulos.tar.gz','ultra-esp.img','disco-bmo.img','sistema-a.erofs','datos.ext4','brave-origen.txt','brave-bibliotecas.txt','heroic-origen.txt','heroic-bibliotecas.txt','sistema-paquetes.txt','source-bundle.tar.gz'); if($Perfil -eq 'pc'){$files+='disco-bmo-doble.img'}}
    foreach($file in $files){
        & scp.exe -i $key -P 12222 -o BatchMode=yes -o KexAlgorithms=curve25519-sha256 -o $known ('builder@127.0.0.1:/home/builder/linux-reconstruido/artifacts/'+$Perfil+'/'+$file) $out
        if($LASTEXITCODE -ne 0){throw "ROJO: falta descargar $file"}
    }
    $sumEntries=@{}
    foreach($line in Get-Content (Join-Path $out 'SHA256SUMS')){
        if($line -notmatch '^([0-9a-fA-F]{64})  (.+)$'){throw 'ROJO: formato desconocido en SHA256SUMS.'}
        $name=[IO.Path]::GetFileName($Matches[2])
        if($sumEntries.ContainsKey($name)){throw "ROJO: entrada duplicada en SHA256SUMS para $name."}
        $sumEntries[$name]=$Matches[1]
    }
    foreach($file in $files | Where-Object {$_ -ne 'SHA256SUMS'}){
        if(-not $sumEntries.ContainsKey($file)){throw "ROJO: SHA256SUMS no registra $file."}
        if((Get-FileHash (Join-Path $out $file)).Hash -ine $sumEntries[$file]){throw "ROJO: hash incorrecto en el archivo descargado $file."}
    }
    Write-Host 'VERDE: artefactos descargados y hashes verificados. Arranque todavia pendiente.'
}elseif($Accion -eq 'Ver'){
    $kernel=Join-Path $project ('build/'+$local[$Perfil]+'/bzImage-tiny64')
    if(-not(Test-Path -LiteralPath $kernel)){throw 'AMARILLO: primero completar Compilar y Descargar; aun no hay kernel listo para mostrar.'}
    $expected=((Get-Content (Join-Path $project ('build/'+$local[$Perfil]+'/SHA256SUMS')) -First 1) -split '\s+')[0]
    if((Get-FileHash $kernel).Hash -ine $expected){throw 'ROJO: kernel distinto del artefacto verificado.'}
    $qemu=Join-Path $env:ProgramFiles 'qemu/qemu-system-x86_64.exe'
    & $qemu -name ('ULTRA LinuX - '+$Perfil) -machine pc -accel whpx -cpu host -smp 1 -m 1024 -kernel $kernel -append 'console=ttyS0,115200 console=tty0 rdinit=/init panic=-1 noapic quiet GLIBC_TUNABLES=glibc.cpu.hwcaps=SHSTK:glibc.cpu.x86_shstk=on' -nic none -display gtk -serial stdio -no-reboot
    if($LASTEXITCODE -ne 0){throw 'ROJO: QEMU no pudo ejecutar el kernel; revisar aceleracion y salida.'}
}elseif($Accion -eq 'VerDisco'){
    # Boots the disk image the way a PC does: UEFI firmware, GPT, ESP, BOOTX64.EFI. No -kernel, no GRUB.
    $dir=Join-Path $project ('build/'+$local[$Perfil])
    $img=Join-Path $dir 'ultra-esp.img'
    if(-not(Test-Path -LiteralPath $img)){throw "AMARILLO [SIN-DISCO]: el perfil $Perfil no tiene ultra-esp.img; usar -Perfil generico tras Compilar y Descargar."}
    $sums=Get-Content (Join-Path $dir 'SHA256SUMS')
    $expected=(($sums | Where-Object {$_ -match 'ultra-esp\.img'}) -split '\s+')[0]
    if((Get-FileHash $img).Hash -ine $expected){throw 'ROJO [HASH]: la imagen de disco no coincide con SHA256SUMS.'}
    $share=Join-Path $env:ProgramFiles 'qemu/share'
    $vars=Join-Path $dir 'ovmf-vars.fd'
    Copy-Item (Join-Path $share 'edk2-i386-vars.fd') $vars -Force
    $qemu=Join-Path $env:ProgramFiles 'qemu/qemu-system-x86_64.exe'
    & $qemu -name ('ULTRA LinuX - disco EFI') -machine pc -accel whpx -cpu host -smp 2 -m 1024 -drive ('if=pflash,format=raw,readonly=on,file='+(Join-Path $share 'edk2-x86_64-code.fd')) -drive ('if=pflash,format=raw,file='+$vars) -drive ('file='+$img+',format=raw,if=virtio,snapshot=on') -nic none -display gtk -serial stdio -no-reboot
    if($LASTEXITCODE -ne 0){throw 'ROJO: QEMU no pudo arrancar el disco; revisar firmware y salida.'}
}
