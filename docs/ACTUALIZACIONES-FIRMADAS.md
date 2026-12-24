# Canal de versiones firmadas

ULTRA ya puede preparar y validar paquetes de sistema firmados por Ed25519. El
descargador consulta los GitHub Releases del repositorio oficial y deja el
kernel y la imagen EROFS en una carpeta de staging solo después de validar la
firma y sus SHA-256. **Todavía no instala la imagen:** el arranque actual no
tiene ranuras A/B ni reversión automática, así que escribirla sobre el sistema
en uso podría dejar el PC sin arranque.

## Qué queda registrado

Cada paquete lleva `ultra-release.json` y su firma binaria
`ultra-release.json.sig`. El manifiesto enlaza la versión, canal, perfil,
versión del kernel, commit fuente limpio y hashes/tamaños de los artefactos.
Incluye también el paquete de fuentes exacto y el inventario de paquetes y
guardianes. La firma cubre esos metadatos y todos los hashes. Los únicos
archivos marcados como instalables son `bzImage-tiny64` y `sistema-a.erofs`.

`construir-kernel.ps1` registra el commit y si el árbol de fuentes tenía cambios
al compilar, incorpora el paquete de fuentes en los artefactos y comprueba los
hashes de cada descarga. El publicador rechaza una compilación con cambios sin
confirmar. Los hashes detectan corrupción accidental; la firma Ed25519 y la
clave pública fijada por ULTRA autentican quién autorizó esa versión.

## Preparar una clave del dueño

Crear la clave privada una sola vez en un medio cifrado y guardado fuera del
repositorio; idealmente mantenerla desconectada salvo al firmar. **No subirla a
GitHub, al taller QEMU ni al PC que recibe actualizaciones.** La clave pública
se distribuirá dentro de una futura imagen oficial:

```sh
openssl genpkey -algorithm ED25519 -out /ruta/cifrada/ultra-release-ed25519-private.pem
openssl pkey -in /ruta/cifrada/ultra-release-ed25519-private.pem -pubout -out /ruta/cifrada/update-ed25519.pub
```

La imagen instalada todavía no incluye una clave pública ULTRA. Hasta fijar y
publicar esa clave, `fetch` y `verify` exigen que se indique explícitamente una
clave pública de confianza.

Al construir la siguiente imagen, el propietario puede instalar la clave
pública revisada en `src/rootfs/keys/update-ed25519.pub`. El constructor valida
que sea Ed25519 y la copia a `/etc/ultra/update-ed25519.pub`; si no está, deja
un aviso en el registro y mantiene el comando cerrado.

## Firmar una versión

Después de compilar y descargar un perfil limpio `generico` o `pc`, desde la
raíz del repositorio:

```sh
python3 scripts/ultra-release.py prepare \
  --artifacts build/pc \
  --version v1.0.0 \
  --channel stable \
  --profile pc \
  --signing-key /ruta/cifrada/ultra-release-ed25519-private.pem \
  --output build/releases/v1.0.0
```

El comando firma y prepara los archivos; **no crea ni publica** el GitHub
Release. Revisar notas, lista de paquetes y perfil, y luego subir todos los
archivos de la carpeta de salida como assets del Release con la misma etiqueta.
Una versión de pruebas usa `--channel testing`, una etiqueta preliminar y un
GitHub Release marcado como *pre-release*.

## Descargar y verificar

Con OpenSSL disponible y la clave pública oficial ya distribuida:

```sh
python3 scripts/ultra-release.py fetch \
  --profile pc \
  --channel stable \
  --public-key /etc/ultra/update-ed25519.pub \
  --output /var/lib/ultra/updates
```

Sin `--version`, busca la última versión estable del repositorio. Para fijar una
versión, añade `--version v1.0.0`. El resultado queda en una carpeta nueva,
como `/var/lib/ultra/updates/ultra-v1.0.0-pc`, con el manifiesto, la firma, el
kernel y el sistema. No reemplaza archivos existentes ni toca particiones.

Un paquete completo local se puede verificar antes de publicarlo con:

```sh
python3 scripts/ultra-release.py verify \
  --directory build/releases/v1.0.0 \
  --public-key /ruta/update-ed25519.pub
```

`verify --install-only` revisa solo el kernel y la imagen; se usa en staging,
donde no se descargan fuentes ni metadatos no necesarios para arrancar.

La próxima imagen también ofrecerá `ultra-actualizar` y un acceso en el menú.
No requiere `sudo`: consulta la salud de `/juegos`, exige ext4 limpio, montado y
escribible, y guarda los archivos verificados en
`/juegos/usuarios/ultra/.local/share/ultra/updates`. Está fijado al perfil `pc`
y al canal estable. La imagen ULTRA que ya está instalada no recibe este
comando hasta que se construya y se instale otra imagen.

El supervisor root refresca cada 45 segundos un resumen de salud en
`/run/ultra-almacenamiento.json`. Solo publica los tres puntos de montaje, el
tipo de sistema, el estado ext4, el contador de errores y la hora; omite nombres
de dispositivo. El archivo es de solo lectura para el usuario y caduca para el
actualizador a los 180 segundos. Al cerrar la sesión se retira. Así el comando
de escritorio no ejecuta `dumpe2fs` como usuario ni necesita `sudo`.

## Pendiente antes de actualizar el PC

### Contrato previsto para la activación A/B

El PC actual arranca desde archivos en la partición FAT32 `BMO`, no desde dos
particiones de sistema. Por eso la primera versión A/B debe usar pares
versionados en esa partición: el kernel EFI y `sistema-<kernel_release>.erofs`.
El init ya busca la imagen EROFS cuyo nombre coincide con `uname -r`; los dos
archivos anteriores deben permanecer como recuperación hasta confirmar el
nuevo arranque. Una instalación con particiones GPT etiquetadas necesita su
propio diseño de dos ranuras.

El aplicador privilegiado que falta debe aceptar solo el paquete ya preparado,
revisar otra vez su firma, `/juegos`, la salud/libre espacio de `BMO` y el
perfil; copiar primero a nombres temporales; vaciar cachés de escritura; volver
a leer y comparar hashes; y renombrar a nombres versionados. No debe reemplazar
la imagen activa ni aceptar rutas o comandos que el usuario proporcione.

Para el primer arranque de prueba, debe guardar `BootOrder`, conservar una
entrada EFI del último kernel bueno, solicitar el kernel nuevo con `BootNext`
y poner temporalmente la recuperación antes de otras entradas. Al volver a
arrancar el kernel anterior, ULTRA podrá detectar que la prueba no se confirmó,
deshacer el estado pendiente y restaurar el orden original. El nuevo sistema
solo se promociona después de iniciar la sesión gráfica y comprobar disco,
red, gráficos y su EROFS. La promoción debe guardar el kernel previo como otra
entrada recuperable antes de cambiar cuál es el predeterminado. También debe
coordinarse con `perfil.c`: el kernel genérico no puede saltar por sí solo al
perfil PC antiguo mientras una actualización del perfil PC está en prueba.

Esto no garantiza por sí solo recuperación de un kernel que se queda congelado:
sin watchdog, el dueño tendría que reiniciar y seleccionar la entrada anterior.
También hay que probar qué hace el firmware real si falla un arranque elegido
con `BootNext`; no se debe suponer que todos los firmwares reaccionan igual. La
interfaz no ofrecerá “Aplicar” hasta implementar y probar ese contrato.

1. Crear y respaldar la clave del dueño fuera del repositorio; revisar la clave
   pública en persona, guardarla en `src/rootfs/keys/update-ed25519.pub` y
   fijarla en una imagen ULTRA.
2. Añadir al repositorio un GitHub Release oficial con manifiesto, firma y
   assets; aún no hay una versión publicada que `fetch` pueda descargar.
3. Diseñar las particiones/archivos A y B y la selección EFI de arranque.
4. Añadir una acción administrativa concreta que escriba únicamente la ranura
   inactiva, compruebe espacio/salud, valide de nuevo los hashes y conserve la
   ranura anterior.
5. Probar en QEMU los fallos de red, disco lleno, firma errónea, corte de
   energía y primer arranque; después, confirmar recuperación en hardware.
6. Probar el comando `ultra-actualizar` y su acceso gráfico; después integrar
   confirmación, progreso y la acción A/B en la interfaz ULTRA.

Hasta cerrar esos pasos, usa este comando para **descargar/verificar** cuando se
publique un release; no hay todavía un comando seguro para aplicarlo al PC.

## Modelo A/B de transacción (laboratorio, sin escrituras)

scripts/ultra-ab-plan.py representa la preparación y la decisión tras el
arranque. Rechaza firmware con BootNext previo, entrada duplicada o
inexistente, otro perfil, almacenamiento no confirmado, archivos FAT32
de 4 GiB o más y espacio insuficiente guardando la generación anterior.
No permite usar la misma versión de uname -r para dos imágenes: el init
elige EROFS usando esa identidad, por lo que dos contenidos diferentes
requieren kernels con identificadores distintos o un protocolo futuro
alternativo. El orden ajeno se conserva y se planea BootNext solamente
para una entrada nueva del candidato. La promoción exige confirmaciones
de imagen, perfil, almacenamiento, gráficos, escritorio y red. La
recuperación del kernel previo restaura el orden original, sin borrar
el candidato. Un arranque no identificado detiene la operación.

Es un modelo puro, probado con datos sintéticos. No valida una firma
real, no crea entradas EFI, no modifica la partición BMO y todavía no
se conecta a perfil.c. La siguiente etapa requiere persistencia duradera
del estado, comprobación de imágenes y firma en el aplicador privilegiado,
coordinación con perfil.c y prueba de corte en QEMU.
### Registro de transacción y lectura posterior

scripts/ultra-ab-journal.py añade un registro con generaciones y transiciones.
Un estado de prueba se guarda antes de solicitar BootNext; sólo se marca
armado al comprobar el orden y BootNext efectivos. Si se interrumpe entre
escribir firmware y guardar "armado", reconciliará a partir del arranque
observado. La decisión de promover o revertir queda pendiente hasta una
lectura posterior que confirme orden, BootCurrent y release exactos.
Un bloqueo de fichero y una comparación de generación impiden sustituir
una transición por una versión obsoleta. Se escribe un temporal, fsync,
renombrado atómico y fsync del directorio en Linux. Si el proceso cae
antes de renombrar, la versión anterior queda disponible.

Seis pruebas sintéticas, incluyendo fallo antes del renombrado, pasaron
en Windows; las operaciones dir-fsync de Linux requieren el banco QEMU.
Ninguna función escribe EFI ni A:. No es aún el instalador ni demuestra
que un firmware recupere correctamente un kernel congelado.
