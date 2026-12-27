# Contratos estrictos de Grafito

- Leer primero `../../docs/GRAFITO-054-REGLAS-VULKAN-KMS.md` y su JSON. Cada cambio pertenece a una regla e identifica su capa, contrato, prueba, error y rollback.
- Prioridad vinculante: P0 propiedad/seguridad/recuperación; P1 medición/rendimiento; P2 compatibilidad; P3 estética. Ningún ahorro puede violar P0. No introducir ciclos ni dependencias de core portable hacia Wayland/DRM/Vulkan/servicios.
- El supervisor es dueño del seat y recuperación; el coordinador de salida es dueño del commit y flip; el backend Vulkan de descriptores, memoria, fences y recursos GPU; el adaptador Wayland de surfaces y release; la política de foco/ventanas es independiente; la UI solo usa contratos públicos. No escribir estados de otra capa directamente.
- No reutilizar buffer, descriptor ni FD mientras exista trabajo GPU/KMS pendiente. No activar direct scanout por TEST_ONLY; exigir elegibilidad, fallback y prueba real. No desactivar sincronización, OOM, o protecciones para simular rendimiento.
- No crear `wait_idle`, polling frenético, hilos residentes ni lecturas/disco en camino caliente sin medición y presupuesto. Los informes separan juego, callbacks, submit y flips, incluyen gaps largos y no registran teclas ni datos privados.
- Cada script Linux ejecutable debe conservar LF y shebang e invocarse directamente en prueba. Manifestar SHA de assets/binaries, no editar A: para probar. QEMU aislado y metal son gates distintos. 0.50 estable, 0.52 rollback C y rescate Hyprland deben mantenerse.
- Usar los planes SUPER GRAFO por módulo, validar huella actual y registrar evidencia concreta antes de marcar aplicado/verificado. El grafo léxico no certifica pruebas.
- Cambios locales por etapa, `git diff --check`, tests, documentación y evidencia. No push, instalación física ni promoción sin autorización y verificación. Si hay ambigüedad, mantener el camino conocido y documentar el bloqueo.

- Inspiracion BMO: Invoke tipado con identidad, admision, propietario y terminacion unica; Wait con identidad/generacion, plazo monotono, cancelacion y error explicito. No convertirlos en syscalls ni permitir esperas infinitas; respetar fences/releases y responsabilidad por capa. Reglas BMO-01 a BMO-08.

- Guardian GUARD-01 a GUARD-08: reportar bloqueo con fase/plazo, reloj monotono y aviso deduplicado. Dormir sin trabajo, no confundir timeout con liberacion. El worker interno reporta, no mata apps, no modifica reloj/OOM/driver. Recuperacion del seat y watchdog externo son responsabilidades separadas; no declararlos verificados sin inyeccion y prueba metal.

- Antes de modificar Grafito, consultar `../../docs/GRAFITO-056-MODULOS.json` y ejecutar `python scripts/verificar_grafito_modulos.py` desde la raiz del repositorio. Todo archivo versionado o nuevo no ignorado debe tener un solo propietario y rol; actualizar el mapa si se agrega o mueve. La clasificación no certifica dependencias ni permisos; verificar con SUPER GRAFO, revisión de contratos y pruebas. No dividir archivos grandes por número de líneas, sino por frontera de responsabilidad y gate.
