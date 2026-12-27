# Grafito / SteamOS 3.9.10 y 3.10.3 — traducción a contratos

Autor: Eddi Andreé Salazar Matos · 27-12-2026. SteamOS 3.9.10 estable y 3.10.3 beta del 21 de diciembre; 3.10.3 Preview del 17; no confundir las ramas. Fuente oficial: https://steamcommunity.com/app/1675200/announcements (consultada 27-12-2026). El cambio estable 3.9.10 es mayormente de carga/controladores/estabilidad; la rama 3.10 y estable 3.9.8 contienen las lecciones gráficas sustanciales.

| Referencia oficial | Aplicación a Grafito | Gate |
|---|---|---|
| Ritmo de cuadros con y sin VRR, arreglo de divisores del limitador (3.9.8) | Reloj de salida basado en mHz reales, slots racionales; no forzar el juego a 75 Hz | 30/60/120 y 60/74.973, pruebas A/B con/sin cap |
| CPU tarda en despertar de reposo profundo (3.9.8) | Medir lead de despertar y feedback de KMS; jamás desactivar C-states ni forzar prioridades/turbo sin demostración | tiempos CPU por fase/temperatura/consumo |
| Frames viejos, parpadeo, lockups/errores al cerrar (3.10) | Identidad de epoch, sequence, adquisición y retiro del FB; descartar feedback viejo sin liberar objetos | fallos de orden, carga alta y retorno al escritorio |
| Cursor bajo VRR (3.10) | Distinguir VRR y tasa fija; no forzar frecuencia del panel en movimiento; actualizar cursor con su contrato | VRR solo si EDID/driver/CRTC lo confirman; si no usar modo actual |
| Popups y overlays de terceros (3.10.3) | Superficies transitorias X11/xdg_popup/subsurface con foco y duración; revocar bypass cuando hay overlays | GTK/Qt, Steam/Proton, Brave y restauración exacta |
| EDID defectuoso, modos y resolución/VRR (Preview) | Validar EDID y estado DRM, transacción con rollback y recuperación | cambio de modo/revoke aislado, no inventar refresh |
| NVIDIA: estabilidad, mesh shaders Turing+ (3.10) | Comprobar capabilities Linux de la RTX 3060; mesh shaders no son requisito para composición 2D | medir before/after GPU; sin imponer nueva API |
| VK_EXT_present_timing (3.10) | WSI puede dar estadísticas y targets de swapchain; NO reemplaza KMS directo de Grafito | comprobar extensión, feature y surface flags, usar sólo en backend WSI compatible |
| Audio y shortcuts (3.10) | pruebas de mute/mono/teclas de modificador durante sesión, sin reset de audio forzado | fixtures GTK y PipeWire, no volumen excesivo |
| AMD APU IOMMU (3.10.3) | específico de APU, no trasladar a RTX 3060 dedicada ni tocar IOMMU | no aplicable al hardware actual |

## Contrato nuevo: frame_pacing (portable, sin activar el scheduler)
`FrameClock` consume únicamente feedback KMS verificado (epoch, sequence, timestamp ns mismo dominio) y calcula el primer refresh futuro compatible con un presupuesto observado. Reserva de una presentación pendiente evita regresar al mismo slot. Si un feedback vuela fuera de orden, no mueve anchor. Si el sistema retrasa el cálculo y pierde plazo, busca el próximo slot viable, no lanza ráfaga de frames pasados. No genera FPS ni mide input lag. `fixed_cap_slot` prueba cadencia racional: 30 sobre 120 produce cuatro intervalos exactos por frame; 60 sobre 75 produce intervalos 1/2, legítimos sin VRR. La RTX del usuario opera a 74.973 Hz según información física anterior; no redondear para temporizar. Variable refresh sin predicción fija. Ningún acceso GPU/DRM, no allocations, no clock global, no sleep y no cambio de kernel. No conectar a la ruta real mientras el commit actual sea bloqueante y el loop no tenga feedback de evento identificado. Antes de activar: lifetime fuerte de wl_buffer, acquire/release, propiedad de terminal, watchdog y recuperación. 0.55 continúa instalada, lote A 0.56 permanece tal cual.

### Fuentes técnicas
- Khronos: https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_present_timing.html y https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_present_timing.html ; dependencia de VK_KHR_swapchain y tiempos por operación, no del acceso DMA/KMS.
- Gamescope upstream: https://github.com/ValveSoftware/gamescope/pulls ; PR 2565 caché de check XWayland, 2621 textura de subsurface/popup, 2640 migración protocolos, 2642 PipeWire. Son propuestas abiertas, no asumir publicadas en 3.10.3. Inspiración para cachear únicamente política/estructura con invalidación, nunca el readiness.
- Referencia previa: docs/GRAFITO-056-CARRILES-Y-PRESUPUESTO.md. Mantener las reglas P0–P3 y el plan SUPER GRAFO, no reimplantar Arch ni cambiar hardware por coincidencia de changelog.

**Verificación:** 8 pruebas nuevas + 54 previas = 62/62 core Rust Windows. Variante no-alloc PASS. SUPER GRAFO plan grafito056-steamos-pacing con 7 grupos pendientes (mapa en evidencias). Este cambio no está vinculado al ELF del lote A ni se ha ejecutado en Linux KMS.
