-- SPDX-License-Identifier: GPL-2.0-only
-- ULTRA / BMO-X Neon: shell original para Hyprland 0.57. Acento hielo, esquinas rectas.
local vivo = os.getenv("ULTRA_EFECTOS") ~= "sobrio"
-- NVIDIA + XWayland/Wine: preferir cursor compuesto hasta validar el plano HW.
-- ULTRA_RENDER_MODE lo entrega ultra-sesion segun el dispositivo real.
local cursor_compatible = os.getenv("ULTRA_RENDER_MODE") == "nvidia"
-- Only the installed capture tool gets this explicit permission; no wildcard apps.
hl.permission("^/usr/bin/grim$", "screencopy", "allow")
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = 1 })
hl.config({
    debug = { enable_stdout_logs = true },
    general = { gaps_in = 5, gaps_out = 10, border_size = 2, layout = "dwindle" },
    decoration = {
        rounding = 6,
        blur = { enabled = false, size = 3, passes = 1 },
        -- Brillo hielo en la ventana activa; sombra negra en las demas.
        shadow = { enabled = vivo, range = 18, render_power = 3, color = "rgba(00000070)", color_inactive = "rgba(00000099)" },
    },
    animations = { enabled = vivo },
    input = { kb_layout = "us", follow_mouse = 1, accel_profile = "flat" },
    cursor = {
        enable_hyprcursor = false,
        no_hardware_cursors = cursor_compatible and 1 or 2,
        hide_on_key_press = false, hide_on_touch = false, inactive_timeout = 0,
    },
    misc = { disable_hyprland_logo = true, force_default_wallpaper = 0 },
})
-- Dominio inicial por perfil; no se vigila CPU/GPU ni se reimpone al restaurar.
-- Games only: known classes, not every Wine .exe, Steam client or a launcher.
hl.window_rule({
    name = "ultra-dominio-juego",
    match = { class = "^(steam_app_[0-9]+|dota2|dota_linux64|gamescope|DyingLightGame_x64_rwdi[.]exe|Cyberpunk2077[.]exe|Warframe[.]x64[.]exe)$",
              modal = false, float = false },
    fullscreen = true, content = "game",
})
-- Full work area for heavy native editors; normal panel stays visible.
hl.window_rule({
    name = "ultra-dominio-taller",
    match = { class = "^(blender|Blender|org[.]blender[.]Blender|Godot|godot|UnrealEditor)$",
              modal = false, float = false },
    maximize = true,
})
-- Known Steam informational popups do not initiate focus; normal Steam stays usable.
hl.window_rule({
    name = "ultra-steam-aviso",
    match = { class = "^(steam|Steam)$", title = "^(Steam - News|Steam News|Friends List|Lista de amigos|Noticias de Steam)$", modal = false },
    no_initial_focus = true,
})
-- Solo el lanzador: el juego conserva su geometria y pantalla completa.
hl.window_rule({
    name = "ultra-redlauncher",
    match = { class = "^(REDlauncher[.]exe|REDprelauncher[.]exe)$" },
    float = true, center = true,
})
hl.window_rule({ name = "ultra-centro", match = { title = "^ULTRA Desktop$" }, float = true, center = true })
hl.window_rule({ name = "ultra-entrada", match = { class = "^ultra-entrada$" }, float = true, center = true })
hl.window_rule({ name = "ultra-portapapeles", match = { class = "^ultra-portapapeles$" }, float = true, center = true })
hl.window_rule({
    name = "ultra-almacenamiento",
    match = { class = "^zenity$", title = "^(Almacenamiento ULTRA|Revisar registros)$" },
    float = true,
    center = true,
})
hl.curve("ultraEase", { type = "bezier", points = { {0.16, 1}, {0.3, 1} } })
hl.curve("lineal", { type = "bezier", points = { {0, 0}, {1, 1} } })
hl.animation({ leaf = "windows", enabled = true, speed = 4, bezier = "ultraEase", style = "popin 90%" })
hl.animation({ leaf = "windowsOut", enabled = true, speed = 2, bezier = "ultraEase", style = "popin 94%" })
hl.animation({ leaf = "windowsMove", enabled = true, speed = 3.5, bezier = "ultraEase" })
hl.animation({ leaf = "fade", enabled = true, speed = 2, bezier = "ultraEase" })
hl.animation({ leaf = "layers", enabled = true, speed = 2.5, bezier = "ultraEase", style = "slide" })
hl.animation({ leaf = "workspaces", enabled = true, speed = 4, bezier = "ultraEase", style = "slide" })
hl.animation({ leaf = "specialWorkspace", enabled = true, speed = 4, bezier = "ultraEase", style = "slidevert" })
-- Short, distinct menu entrances; global reduced/game mode still disables animations.
hl.layer_rule({ name = "ultra-super-menu", match = { namespace = "^ultra-super-menu$" }, animation = "popin 92%" })
hl.layer_rule({ name = "ultra-super-captura", match = { namespace = "^ultra-super-captura$" }, animation = "slide top" })
hl.layer_rule({ name = "ultra-super-atajos", match = { namespace = "^ultra-super-atajos$" }, animation = "slide right" })
hl.animation({ leaf = "border", enabled = true, speed = 3, bezier = "ultraEase" })
-- Borde que gira (6 s por vuelta). Redibuja mientras haya una ventana con borde visible;
-- con efectos reducidos (Super+Shift+A) se detiene junto con el resto de animaciones.
hl.animation({ leaf = "borderangle", enabled = false, speed = 60, bezier = "lineal", style = "loop" })
hl.config({ general = { col = {
    active_border = { colors = {"rgba(e9ba55ff)"}, angle = 45 },
    inactive_border = "rgba(30343cff)", nogroup_border_active = "rgba(e9ba55ff)",
} } })
-- Focus is semantic, not the accent of the desktop. This named rule also
-- keeps gold when ultra-personalizar applies a different global accent.
hl.window_rule({ name = "ultra-onix-relacion", match = { tag = "ultra-relacionada", focus = false },
    border_color = { colors = {"rgba(5ad8ffff)", "rgba(c7b5edff)"}, angle = 45 } })
hl.window_rule({ name = "ultra-onix-foco", match = { focus = true },
    border_color = "rgba(e9ba55ff)" })
-- Only real Hyprland groups get the family treatment by default: no app-id,
-- title or PID guessing, no auto-grouping of independent browser windows.
hl.config({ group = {
    col = {
        border_active = "rgba(e9ba55ff)",
        border_inactive = { colors = {"rgba(5ad8ffff)", "rgba(c7b5edff)"}, angle = 45 },
        border_locked_active = "rgba(e9ba55ff)",
        border_locked_inactive = "rgba(c7b5edff)",
    },
    groupbar = {
        blur = false, gradients = false, font_size = 10, height = 22,
        disable_when_only = true, indicator_height = 3, rounding = 3,
        middle_click_close = false,
        col = { active = "rgba(e9ba55ff)", inactive = "rgba(5ad8ffff)",
                locked_active = "rgba(e9ba55ff)", locked_inactive = "rgba(c7b5edff)" },
    },
} })

hl.on("hyprland.start", function()
    hl.exec_cmd("/usr/local/libexec/ultra-iniciar-escritorio")
end)
hl.on("config.reloaded", function()
    hl.exec_cmd("/usr/local/bin/ultra-entrada restaurar")
end)
hl.bind("SUPER + Return", hl.dsp.exec_cmd("ultra-terminal"))
hl.bind("SUPER + M", hl.dsp.exec_cmd("ultra-entrada"))
hl.bind("SUPER + CTRL + M", hl.dsp.exec_cmd("ultra-entrada"))
hl.bind("ALT + F2", hl.dsp.exec_cmd("ultra-centro buscar"))
hl.bind("SUPER + I", hl.dsp.exec_cmd("ultra-centro ajustes"))
hl.bind("CTRL + SHIFT + Escape", hl.dsp.exec_cmd("ultra-terminal --fullscreen --title=ULTRA-Tareas ultra-aplicaciones"))
hl.bind("SUPER + R", hl.dsp.exec_cmd("ultra-centro buscar"))
hl.bind("SUPER + CTRL + R", hl.dsp.exec_cmd("ultra-personalizar lanzador"))
hl.bind("SUPER + SHIFT + R", hl.dsp.exec_cmd("ultra-super historial"))
hl.bind("SUPER + E", hl.dsp.exec_cmd("ultra-archivos"))
hl.bind("SUPER + F", hl.dsp.exec_cmd("ultra-buscar-archivos"))
hl.bind("SUPER + SHIFT + F", hl.dsp.exec_cmd("ultra-personal abrir"))
hl.bind("SUPER + F7", hl.dsp.exec_cmd("ultra-espacio panel"))
hl.bind("SUPER + ALT + E", hl.dsp.exec_cmd("ultra-archivos --clasico"))
hl.bind("SUPER + CTRL + E", hl.dsp.exec_cmd("ultra-carpetas"))
hl.bind("SUPER + N", hl.dsp.exec_cmd("mousepad"))
hl.bind("SUPER + B", hl.dsp.exec_cmd("ultra-brave"))
hl.bind("SUPER + SHIFT + D", hl.dsp.exec_cmd("ultra-discord"))
hl.bind("SUPER + U", hl.dsp.exec_cmd("ultra-usb menu"))
hl.bind("SUPER + G", hl.dsp.exec_cmd("ultra-brave brave://gpu"))
hl.bind("SUPER + H", hl.dsp.exec_cmd("ultra-terminal --ayuda"))
hl.bind("SUPER + SPACE", hl.dsp.exec_cmd("ultra-centro apps"))
hl.bind("SUPER + SHIFT + SPACE", hl.dsp.exec_cmd("ultra-ambiente menu"))
hl.bind("SUPER + F1", hl.dsp.exec_cmd("ultra-terminal --ayuda"))
hl.bind("SUPER + Tab", hl.dsp.exec_cmd("ultra-centro escritorios"))
hl.bind("SUPER + S", hl.dsp.exec_cmd("ultra-super captura"))
hl.bind("SUPER + SHIFT + A", hl.dsp.exec_cmd("ultra-ambiente alternar"))
hl.bind("SUPER + SHIFT + P", hl.dsp.exec_cmd("ultra-personalizar menu"))
hl.bind("SUPER + SHIFT + I", hl.dsp.exec_cmd("ultra-incidente guardar"))
hl.bind("Print", hl.dsp.exec_cmd("ultra-captura pantalla"))
hl.bind("SUPER + SHIFT + S", hl.dsp.exec_cmd("ultra-captura region"))
hl.bind("ALT + Print", hl.dsp.exec_cmd("ultra-captura ventana"))
hl.bind("SUPER + Print", hl.dsp.exec_cmd("ultra-captura ventana"))
hl.bind("SUPER + C", hl.dsp.exec_cmd("makoctl dismiss -a"))
hl.bind("SUPER + SHIFT + N", hl.dsp.exec_cmd("makoctl restore"))
hl.bind("SUPER + SHIFT + V", hl.dsp.exec_cmd("ultra-portapapeles menu"))
hl.bind("SUPER + V", hl.dsp.exec_cmd("ultra-portapapeles menu"))
hl.bind("SUPER + period", hl.dsp.exec_cmd("ultra-emoji"))
hl.bind("SUPER + A", hl.dsp.exec_cmd("ultra-sonido panel"))
hl.bind("SUPER + CTRL + A", hl.dsp.exec_cmd("ultra-sonido panel"))
hl.bind("SUPER + ALT + A", hl.dsp.exec_cmd("ultra-audio menu"))
hl.bind("SUPER + J", hl.dsp.exec_cmd("ultra-juegos menu"))
hl.bind("SUPER + F10", hl.dsp.exec_cmd("ultra-terminal --title='ULTRA / Juegos en vivo' ultra-juegos-vivo panel"))
hl.bind("SUPER + F9", hl.dsp.exec_cmd("ultra-tarjetas alternar"))
hl.bind("SUPER + F8", hl.dsp.exec_cmd("ultra-energia menu"))
hl.bind("SUPER + Escape", hl.dsp.exec_cmd("ultra-terminal --fullscreen --title='ULTRA / Aplicaciones' ultra-aplicaciones"))
hl.bind("SUPER + F11", hl.dsp.exec_cmd("ultra-diagnostico-juego iniciar"))
hl.bind("SUPER + SHIFT + F11", hl.dsp.exec_cmd("ultra-diagnostico-juego marcar"))
hl.bind("SUPER + CTRL + F11", hl.dsp.exec_cmd("ultra-terminal --title='ULTRA / Warframe diagnostico' ultra-diagnostico-juego panel"))
hl.bind("SUPER + SHIFT + G", hl.dsp.exec_cmd("ultra-graficos menu"))
hl.bind("SUPER + P", hl.dsp.exec_cmd("ultra-pantallas menu"))
hl.bind("SUPER + SHIFT + E", hl.dsp.exec_cmd("ultra-windows"))
hl.bind("XF86AudioRaiseVolume", hl.dsp.exec_cmd("ultra-audio subir"), { repeating = true })
hl.bind("XF86AudioLowerVolume", hl.dsp.exec_cmd("ultra-audio bajar"), { repeating = true })
hl.bind("XF86AudioMute", hl.dsp.exec_cmd("ultra-audio silencio"))
hl.bind("SUPER + Q", hl.dsp.window.close())
hl.bind("ALT + F4", hl.dsp.window.close())
hl.bind("ALT + Tab", hl.dsp.window.cycle_next())
hl.bind("ALT + SHIFT + Tab", hl.dsp.window.cycle_next({ next = false }))
hl.bind("CTRL + ALT + T", hl.dsp.exec_cmd("ultra-terminal"))
hl.bind("SUPER + CTRL + V", hl.dsp.window.float({ action = "toggle" }))
hl.bind("SUPER + SHIFT + M", hl.dsp.exit())
for _, direction in ipairs({"left", "right", "up", "down"}) do
    hl.bind("SUPER + " .. direction, hl.dsp.focus({ direction = direction }))
    hl.bind("SUPER + SHIFT + " .. direction, hl.dsp.window.move({ direction = direction, group_aware = false }))
end
for i = 1, 9 do
    hl.bind("SUPER + " .. i, hl.dsp.focus({ workspace = i }))
    hl.bind("SUPER + SHIFT + " .. i, hl.dsp.window.move({ workspace = i }))
end
hl.bind("SUPER + mouse:272", hl.dsp.window.drag(), { mouse = true })
hl.bind("SUPER + mouse:273", hl.dsp.window.resize(), { mouse = true })

-- Explicit relationship labels do not change window layout. Real groups
-- remain a deliberate action. No event loop, PID matching or decoration plugin.
hl.bind("SUPER + CTRL + Y", hl.dsp.window.tag({ tag = "ultra-relacionada" }))
hl.bind("SUPER + ALT + Y", hl.dsp.group.toggle())
hl.bind("SUPER + ALT + left", hl.dsp.window.move({ into_or_create_group = "l" }))
hl.bind("SUPER + ALT + right", hl.dsp.window.move({ into_or_create_group = "r" }))
hl.bind("SUPER + ALT + down", hl.dsp.window.move({ out_of_group = true }))
-- Keep the old diagnostic Super+F11. These are separate native states.
hl.bind("SUPER + F12", hl.dsp.window.fullscreen({ mode = "maximized", action = "toggle" }))
hl.bind("SUPER + KP_5", hl.dsp.window.fullscreen({ mode = "maximized", action = "toggle" }))
hl.bind("SUPER + KP_Begin", hl.dsp.window.fullscreen({ mode = "maximized", action = "toggle" }))
hl.bind("SUPER + CTRL + N", hl.dsp.exec_cmd("ultra-super avisos"))
hl.bind("SUPER + ALT + F11", hl.dsp.window.fullscreen({ mode = "fullscreen", action = "toggle" }))
