# Grafito 0.53.1: galería y corrección ejecutable de audio

La captura real de la página Sonido reveló un fallo de empaquetado oculto por las pruebas previas (invocaban el archivo mediante Python en vez de ejecutarlo): el helper de 0.53 tenía CRLF, inválido en la línea `#!` para el ejecutor Linux. Se normalizó a LF y se fijó el SHA256 4c6cd48fba15ec9703bb489337689e56aed782c35ea919467ad658d36dcd5a86 en el supervisor. El perfil y el instalador exigen ese binario/script, la interfaz, sus fuentes y activos exactos; se rechaza el antiguo candidato 0.53.1 (60583c5e...) y 0.53 (5400943e...) para instalaciones nuevas. Ninguno se instaló en A:.

La nueva prueba realiza la llamada directa al helper, no usa el intérprete como atajo; salida PipeWire nula y aislada, 500% manual comprobado, retorno 70%, mute, cero reproducción física. Se corrigió también la espera acotada hasta que WirePlumber registra la salida y el orden de visibilidad de GTK al abrir páginas específicas en el fixture.

Galería real: Sonido muestra 70% leído de Grafito_Test_Null, Apariencia muestra selección y persistencia, Notificaciones muestra botón de prueba funcional (no historial), Ratón muestra sensibilidad aplicada en sesión. Cuatro PNG 1030x760 comprimidos sin pérdida de píxeles. 10/10 pruebas QEMU y tres pruebas adicionales de captura; el binario Rust permanece a64e84b59d5fef60b94c4d8415d17c62070d4045c06b2a23ead39390d7dc291a. No afirmar audio físico validado ni FPS del juego.

## Imagen corregida

SHA256 de EROFS e155ea1439a14b97c30a65f565cb26047c94c1acf30c1e96150e2874d4467c52; arranque dual QEMU 0.50/0.53.1, comparación 168882 entradas inalteradas y 13 permitidas. Esta es la única imagen 0.53.1 autorizable después de la galería. A permanece 0.52, respaldo C 0.52 y 0.50 de recuperación conservados.
