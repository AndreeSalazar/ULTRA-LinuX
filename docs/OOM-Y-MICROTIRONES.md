# OOM nativo y presion de memoria durante juegos

Informe fisico del 24 de diciembre de 2026: kernel PC 7.3.0-rc7,
RTX 3060 y sesion Hyprland. El cgroup de usuario registraba 39.102
eventos jerarquicos memory.high, max=0, oom=0, oom_kill=0 y
sock_throttled=5.274. El limite blando era 13.146.783.744 bytes; el duro
14.607.536.128 bytes. Son acumulados de la sesion y sus subgrupos,
no una medicion simultanea con el microtiron ni un diagnostico causal.

El kernel ya cuenta con OOM nativo. ULTRA deja de imponer el limite
blando automatico del 90% de la sesion (memory.high=max), conservando
memory.max y la reserva de RAM del sistema. Los limites manuales de
aplicaciones no cambian. Se configura memory.oom.group=0 para no exigir
la muerte atomica del grupo, y se solicita la politica normal del kernel
(panic_on_oom=0, oom_kill_allocating_task=0); una imposibilidad de aplicarla
se informa. No hay daemon nuevo ni envio de SIGKILL por telemetria.
El limite duro puede cerrar procesos si se agota, como antes.

Comando de escritorio: `ultra oom`. Informa OOM global, eventos
jerarquicos/locales, limites y PSI global y de sesion (CPU, RAM, E/S).
La salida se incluye en el informe GPU; una lectura ausente es NA.
El semaforo distingue cierres, presion por limite y ausencia de datos.

Prueba siguiente: dos sesiones comparables en Dota 2 o Dying Light 2,
mismos ajustes/FPS y escena, medir tiempos de cuadro p95/p99 y deltas
PSI, eventos locales/jerarquicos, GPU y E/S. Un descenso de high sin
mejorar el tiempo de cuadro no acredita arreglar el microtiron.
No cambiar scheduler ni matar juegos sin evidencia.

La modificacion requiere reconstruir la imagen e instalarla; la
verificacion de fixtures no acredita una prueba de OOM ni FPS fisicos.
Referencias: https://docs.kernel.org/admin-guide/cgroup-v2.html
y https://docs.kernel.org/accounting/psi.html.
