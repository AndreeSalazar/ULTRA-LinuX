# ULTRA-LinuX: planes y tareas con SUPER GRAFO

Base: auditoría del 26-12-2026, commit a732235. Motor de grupos: SUPER GRAFO,
commit 93a0205. Se conservan la matriz original y la instalación sin cambios.

## Estado inicial

- 27 planes persistentes SQLite en la memoria de SUPER GRAFO para este proyecto.
- 101 grupos de plan: 68 de origen, 18 referencias, 15 consumidores.
- 641 archivos origen y cinco .gitignore fuera del índice normal, inventariados aparte: 646/646 componentes cubiertos.
- 502 orígenes sin enlaces léxicos conocidos. No son necesariamente independientes: shell, configuración, Python, recursos y entradas de ejecución requieren relaciones adicionales.
- 120 tareas: 78 contratos, 23 categorías de componentes, 15 familias de paquetes (582 registros) y cuatro categorías documentales (2390 rutas).
- Cero planes recortados, cero bloqueados, cero cambios de huellas al reanudar la misma base.
- Dos herramientas nuevas de auditoría posteriores a la foto original se detectan en NUEVOS.tsv.

Las 101 marcas de grupo empiezan pendientes. Los 34 contratos que cumplen en su
alcance previo conservan esa evidencia en TAREAS.tsv; no se convierten
automáticamente en 101 grupos aprobados en la nueva huella. Un mismo archivo
puede pertenecer al impacto de distintos planes. Una referencia por categoría
es una pista de trabajo, no una demostración de una relación ABI o dinámica.

## Archivos de trabajo

| Archivo | Uso |
|---|---|
| REGISTRO.json | Lista fija de raíces por plan; permite restaurar los planes en otro entorno |
| PLANES.tsv | Planes persistidos, alcance, estados y recorte |
| ORIGENES.tsv | 641 raíces y estado de enlace conocido |
| META-NO-INDEXADO.tsv | Cinco reglas de exclusión no indexadas como origen |
| GRUPOS.tsv | Estado, huella, dependencias de grupos y evidencia |
| TAREAS.tsv | Trabajo organizado por categoría, criterio de cierre y prioridad |
| NUEVOS.tsv | Archivos de trabajo fuera de la fotografía original |
| RESUMEN.json | Totales de cobertura |

## Ciclo automatizable de mejora

1. Elegir una tarea P0/P1 en TAREAS.tsv, consultar los grupos asociados.
2. Examinar el grupo y sus referencias, consumidores y posibles pruebas.
3. Cambiar solo lo necesario, ejecutar las pruebas exigidas y guardar evidencia.
4. Consultar la huella actual con grupos_estado. Usar grupos_marcar como aplicado
   o verificado únicamente con evidencia concreta y la huella de ese momento.
5. Recalcular después de cada lote. Un cambio invalida las marcas afectadas.
   Las nuevas rutas se listan como pendientes de clasificación, sin inventar enlaces.
6. Revisar los contratos de aceptación y mantener el rescate antes de instalar.

Desde Windows en la raíz de ULTRA, con SUPER GRAFO release ya compilado:

    python scripts/organizar_planes_super_grafo.py --refresh --runtime-only

Produce PLANES.tsv, GRUPOS.tsv, TAREAS.tsv, NUEVOS.tsv, RESUMEN.json y, cuando hay
diferencias, CAMBIOS.tsv bajo build/super-grafo-planes. No modifica fuentes ni
la instalación. Si se pierde la base local, ejecutar sin --refresh para
reconstruir los planes (las marcas requieren su base SQLite original).

Prioridades iniciales: ARR-07 (selector E firmado), WAY-05 (xdg_popup),
X11-03 (DRI3/GLAMOR), SG-02 (Bash/manifiestos/rutas activas), SG-05 (pruebas
afectadas), SG-04 (dependencias y ABI de paquetes). Luego PKG-04/08 y GPU-11.

No confundir el repositorio de ULTRA con el kernel Linux upstream completo.
Indexar millones de líneas es diferente de resolver todas las dependencias,
reproducir configuraciones de compilación y demostrar corrección en hardware.
