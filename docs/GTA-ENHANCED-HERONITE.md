# Diagnóstico GTA V Enhanced (Epic/Heronite)

El usuario instaló el juego dentro de ULTRA, no en Windows, y se cierra
antes de mostrar la ventana. El informe disponible no contiene el intento.
Heronite 2.0.0 corrigió problemas de integración Epic/Rockstar; conservar
partidas y prefijos, verificar versión y probar el runner apropiado.
El juego usa DirectX 12 mediante VKD3D-Proton. Rockstar permite desactivar
BattlEye para historia; no se intenta saltar su requisito en GTA Online.

`ultra diagnostico gta` lee hasta 256 KiB del launch.log de Heronite
correspondiente al identificador Epic conocido, devuelve únicamente
categorías y edad, y no exporta texto, tokens, cuentas ni rutas.
También se agrega al informe de sesión como usuario UID1000, sin root.
Ausencia de log significa desconocido, no que el juego funcione.
Las menciones de BattlEye y Rockstar no son por sí mismas fallos.
Primero activar registros detallados en Heronite y lanzar una vez.

Referencias: https://heronite.app/changelog/
https://heronite.app/docs/troubleshooting/
https://support.rockstargames.com/articles/1nenwhZlVrJY6CTFeSS2Fx/grand-theft-auto-online-battleye-faq
