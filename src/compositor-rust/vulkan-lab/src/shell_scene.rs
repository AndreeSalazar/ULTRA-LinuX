// SPDX-License-Identifier: GPL-2.0-only
//! Reactive shell preview, driven by the same hit regions as shell_state.
//! The scene presents model states, not the live system's settings or files.
use super::*;
use crate::shell_state::{self as u, App, Rect, Shell};
fn xy(r: Rect) -> (f32, f32, f32, f32) {
    (r.x.into(), r.y.into(), r.w.into(), r.h.into())
}
/// Matte graphite capsule with a single restrained rim. Its geometry is
/// presentation only; the caller continues using the shared Shell hitboxes.
fn chrome_capsule(s:&mut Scene, r:Rect, fill:Col, rim:Col, radius:f32){
    let (x,y,w,h)=xy(r);
    s.round(x,y,w,h,radius,rim);
    s.round(x+1.,y+1.,w-2.,h-2.,(radius-1.).max(1.),fill);
}
fn chrome_hover(state:&Shell,r:Rect)->bool{
    state.pointer.is_some_and(|(x,y)|r.contains(x,y))
}
/// Original monochrome glyphs drawn over a quiet, compact matte dock.
/// All seven icons retain the 43x43 shared action rectangle; no fake apps.
fn dock_symbol(s:&mut Scene,x:f32,y:f32,kind:usize,fg:Col){
    let cx=x+21.5;let cy=y+21.5;
    match kind{
        0=>{for i in 0..2{for j in 0..2{s.round(cx-10.+i as f32*12.,cy-10.+j as f32*12.,8.,8.,2.,fg);}}}
        1=>{
            s.path(&[[cx-12.,cy-10.],[cx+12.,cy-10.],[cx+12.,cy+10.],[cx-12.,cy+10.],[cx-12.,cy-10.]],1.65,fg);
            s.path(&[[cx-7.,cy-4.],[cx-2.,cy],[cx-7.,cy+4.]],1.8,fg);
            s.line([cx+2.,cy+4.],[cx+7.,cy+4.],1.7,fg);
        }
        2=>s.path(&[[cx-12.,cy+10.],[cx-12.,cy-9.],[cx-3.,cy-9.],[cx,cy-5.],[cx+12.,cy-5.],[cx+12.,cy+10.],[cx-12.,cy+10.]],1.8,fg),
        3=>{
            s.circle(cx,cy,11.5,fg);s.circle(cx,cy,9.5,c(0x151921));
            s.tri([[cx+6.,cy-7.],[cx+2.,cy+2.],[cx-7.,cy+6.]],[fg,c(0xd7ceef),fg]);
        }
        4=>{
            s.path(&[[cx-9.,cy-13.],[cx+4.,cy-13.],[cx+9.,cy-8.],[cx+9.,cy+13.],[cx-9.,cy+13.],[cx-9.,cy-13.]],1.6,fg);
            s.path(&[[cx+4.,cy-13.],[cx+4.,cy-8.],[cx+9.,cy-8.]],1.2,fg);
            for yy in [-3.,2.,7.]{s.line([cx-5.,cy+yy],[cx+5.,cy+yy],1.4,fg);}
        }
        5=>s.path(&[[cx-13.,cy],[cx-7.,cy],[cx-4.,cy-9.],[cx+2.,cy+10.],[cx+6.,cy],[cx+13.,cy]],1.9,fg),
        _=>{
            for i in 0..8{let t=i as f32*PI/4.;s.line([cx+t.cos()*8.5,cy+t.sin()*8.5],[cx+t.cos()*12.,cy+t.sin()*12.],3.2,fg);}
            s.circle(cx,cy,9.0,fg);s.circle(cx,cy,5.0,c(0x151921));
        }
    }
}
fn panel_tile(s: &mut Scene, r: Rect, title: &str, status: &str, enabled: bool, accent: Col) {
    let (x, y, w, h) = xy(r);
    s.glass_round(
        x,
        y,
        w,
        h,
        12.,
        c(if enabled { 0x202f35 } else { 0x171b23 }),
    );
    s.round(
        x + 13.,
        y + 14.,
        30.,
        30.,
        9.,
        if enabled { accent } else { c(0x414b57) },
    );
    if enabled {
        s.path(
            &[[x + 21., y + 29.], [x + 26., y + 34.], [x + 35., y + 24.]],
            2.1,
            c(0x102625),
        );
    } else {
        s.line([x + 21., y + 29.], [x + 35., y + 29.], 2.1, c(0x9da7b4));
    }
    s.text(x + 51., y + 24., title, 13., true, c(0xecf0f4));
    s.text(x + 51., y + 42., status, 11., false, c(0xb4bfca));
}
fn slider(s: &mut Scene, r: Rect, label: &str, value: u16, max: u16, note: &str, accent: Col) {
    let (x, y, w, _) = xy(r);
    s.text(x, y - 9., label, 13., true, c(0xecf0f4));
    let v = format!("{value}%");
    let tw = s.text_width(&v, 12., true);
    s.text(x + w - tw, y - 9., &v, 12., true, accent);
    s.round(x, y + 5., w, 10., 5., c(0x37424e));
    let progress = w * value as f32 / max as f32;
    if progress > 0. {
        s.round(x, y + 5., progress, 10., 5., accent);
    }
    s.circle(
        (x + progress).clamp(x + 7., x + w - 7.),
        y + 10.,
        8.,
        c(0xdde7ed),
    );
    s.text(x, y + 34., note, 10., false, c(0xaeb7c3));
}
fn center_panel(s: &mut Scene, state: &Shell, accent: Col, motion: Option<MotionFrame>) {
    let start = s.vertices.len();
    let (x, y, w, h) = xy(u::PANEL);
    let white = c(0xecf0f4);
    let muted = c(0xaeb7c3);
    s.card(x, y, w, h);
    s.text(x + 20., y + 30., "Centro de control", 20., true, white);
    s.text(
        x + 20.,
        y + 48.,
        "Configuración de muestra · LAB",
        11.,
        false,
        muted,
    );
    panel_tile(
        s,
        u::MUTE,
        "Audio",
        if state.muted { "Silencio" } else { "Activo" },
        !state.muted,
        accent,
    );
    panel_tile(
        s,
        u::GAME,
        "Modo juego",
        if state.gaming {
            "Ahorro visual"
        } else {
            "Desactivado"
        },
        state.gaming,
        accent,
    );
    panel_tile(
        s,
        u::NETWORK,
        "Red",
        if state.network {
            "Activada (LAB)"
        } else {
            "Desactivada"
        },
        state.network,
        accent,
    );
    panel_tile(
        s,
        u::REDUCED,
        "Movimiento",
        if state.gaming {
            "Por juego"
        } else if state.reduced {
            "Reducido"
        } else {
            "Normal"
        },
        state.reduced,
        accent,
    );
    slider(
        s,
        u::VOLUME,
        "Volumen",
        state.volume,
        150,
        if state.muted {
            "Silenciado · nivel conservado"
        } else {
            "Control de muestra · máx. 150%"
        },
        accent,
    );
    slider(
        s,
        u::BRIGHTNESS,
        "Brillo",
        state.brightness,
        100,
        "Control de muestra · no altera el monitor",
        accent,
    );
    let (tx, ty, tw, th) = xy(u::THEME);
    s.round(tx, ty, tw, th, 9., c(0x222a34));
    s.glass_round(
        tx + 2. + if state.glass { 0. } else { tw / 2. },
        ty + 2.,
        tw / 2. - 4.,
        th - 4.,
        7.,
        c(0x3b4a55),
    );
    s.center(
        tx + tw / 4.,
        ty + 22.,
        "Cristal",
        12.,
        true,
        if state.glass { accent } else { muted },
    );
    s.center(
        tx + tw * 0.75,
        ty + 22.,
        "Mate",
        12.,
        true,
        if state.glass { muted } else { accent },
    );
    s.text(x + 20., 478., "ACENTO", 10., true, muted);
    for (i, col) in u::ACCENTS.iter().enumerate() {
        let (ax, ay, aw, ah) = xy(u::accent_rect(i));
        s.round(
            ax,
            ay,
            aw,
            ah,
            8.,
            if state.accent == i {
                white
            } else {
                c(0x343d46)
            },
        );
        s.round(ax + 2., ay + 2., aw - 4., ah - 4., 6., c(*col));
        if state.accent == i {
            s.path(
                &[
                    [ax + 23., ay + 15.],
                    [ax + 28., ay + 20.],
                    [ax + 38., ay + 10.],
                ],
                2.,
                c(0x142423),
            );
        }
    }
    s.rect(x + 20., y + h - 64., w - 40., 1., c(0x343d46));
    s.circle(x + 25., y + h - 43., 4., accent);
    s.text(
        x + 37.,
        y + h - 39.,
        if state.gaming {
            "Vulkan · Mate temporal por juego"
        } else {
            "Vulkan · controles aislados"
        },
        12.,
        true,
        white,
    );
    s.text(
        x + 20.,
        y + h - 21.,
        "Sin cambiar el audio, red o pantalla del PC.",
        10.,
        false,
        muted,
    );
    if let Some(f) = motion {
        for v in &mut s.vertices[start..] {
            v.pos[1] += f.panel_y / H * 2.;
            v.color[3] *= f.opacity;
        }
    }
}
fn window_frame(s: &mut Scene, r: Rect, app: App, accent: Col, focus: f32) {
    let (x, y, w, h) = xy(r);
    s.card(x, y, w, h);
    let blend = |a: Col, b: Col| -> Col { core::array::from_fn(|i| a[i] + (b[i] - a[i]) * focus) };
    if focus > 0. {
        s.round(
            x + 1.,
            y + 1.,
            w - 2.,
            h - 2.,
            14.,
            blend(c(0x53616b), accent),
        );
        s.glass_round(x + 3., y + 3., w - 6., h - 6., 12., c(0x202832));
    }

    let inset = if focus > 0. { 3. } else { 1. };
    let title = blend(c(0x252e39), c(0x294047));
    s.glass_round(
        x + inset,
        y + inset,
        w - 2. * inset,
        50. - inset,
        12.,
        title,
    );
    s.rect(x + inset, y + 35., w - 2. * inset, 16., title);
    s.rect(x + 1., y + 50., w - 2., 1., c(0x3e4a56));
    for (i, col) in [0xf27475u32, 0xe5b979, 0x78c997].into_iter().enumerate() {
        let cx = x + 21. + i as f32 * 22.;
        s.circle(cx, y + 25., 6.2, c(col));
        match i {
            0 => {
                s.line([cx - 2.5, y + 22.5], [cx + 2.5, y + 27.5], 1.2, c(0x4f2020));
                s.line([cx + 2.5, y + 22.5], [cx - 2.5, y + 27.5], 1.2, c(0x4f2020));
            }
            1 => s.line([cx - 3., y + 25.], [cx + 3., y + 25.], 1.4, c(0x4b3618)),
            _ => s.path(
                &[[cx - 3., y + 26.], [cx - 3., y + 22.], [cx + 1., y + 22.]],
                1.2,
                c(0x20472e),
            ),
        }
    }
    s.text(x + 90., y + 31., app.label(), 15., true, c(0xecf0f4));
    s.round(x + w - 160., y + 12., 42., 26., 6., c(0x1c252d));
    s.center(x + w - 139., y + 30., "LAB", 10., true, accent);
    if focus > 0. {
        s.circle(x + w - 24., y + 25., 4., a(accent, focus));
    }
}
fn library(s: &mut Scene, r: Rect, state: &Shell, accent: Col) {
    let (x, y, w, h) = xy(r);
    let white = c(0xecf0f4);
    let muted = c(0xb4bfca);
    s.round(x + 1., y + 51., 174., h - 52., 12., c(0x202832));
    s.rect(x + 1., y + 51., 174., h - 65., c(0x202832));
    s.rect(x + 174., y + 51., 1., h - 52., c(0x38424b));
    s.text(x + 19., y + 78., "FAVORITOS", 10., true, muted);
    let sections = ["Inicio", "Documentos", "Proyectos", "Descargas", "Juegos"];
    for (i, name) in sections.into_iter().enumerate() {
        let yy = y + 92. + i as f32 * 44.;
        if i == state.section {
            s.round(x + 10., yy, 154., 39., 8., c(0x33424a));
            s.round(x + 10., yy + 5., 3., 29., 1., accent);
        }
        s.nav_icon(
            x + 21.,
            yy + 11.,
            i,
            if state.section == i { accent } else { muted },
        );
        s.text(
            x + 48.,
            yy + 25.,
            name,
            13.,
            state.section == i,
            if state.section == i { white } else { muted },
        );
    }
    s.text(x + 19., y + h - 70., "UBICACIONES", 10., true, muted);
    s.round(x + 20., y + h - 53., 15., 12., 3., c(0x758595));
    s.text(x + 46., y + h - 42., "ULTRA-LinuX", 13., false, muted);
    let bx = x + w - 108.;
    for i in 0..2 {
        let xx = bx + i as f32 * 42.;
        s.round(
            xx,
            y + 12.,
            40.,
            28.,
            7.,
            if state.list == (i == 1) {
                c(0x46565d)
            } else {
                c(0x1c252d)
            },
        );
        if i == 0 {
            for a in 0..2 {
                for b in 0..2 {
                    s.round(
                        xx + 12. + a as f32 * 9.,
                        y + 19. + b as f32 * 8.,
                        6.,
                        6.,
                        1.,
                        if !state.list { accent } else { muted },
                    );
                }
            }
        } else {
            for a in 0..3 {
                s.line(
                    [xx + 11., y + 19. + a as f32 * 7.],
                    [xx + 29., y + 19. + a as f32 * 7.],
                    1.6,
                    if state.list { accent } else { muted },
                );
            }
        }
    }
    s.text(x + 198., y + 93., sections[state.section], 27., true, white);
    s.text(
        x + 198.,
        y + 119.,
        "Espacios de trabajo · vista de muestra",
        13.,
        false,
        muted,
    );
    s.text(x + 198., y + 145., "BIBLIOTECAS", 10., true, muted);
    let info = [
        ("Documentos", "Archivos personales", 0x76b4e9),
        ("Proyectos", "Entorno de trabajo", 0xab91e6),
        ("Juegos", "Biblioteca local", 0x7bd3ba),
        ("Recursos", "Material y activos", 0xe5b979),
    ];
    for (i, (name, sub, col)) in info.into_iter().enumerate() {
        let rr = u::library_item_rect(r, state.list, i);
        let (xx, yy, ww, hh) = xy(rr);
        let active = state.section == [1, 2, 4, 3][i];
        s.glass_round(
            xx,
            yy,
            ww,
            hh,
            11.,
            if active { accent } else { c(0x3a4754) },
        );
        s.glass_round(
            xx + 1.,
            yy + 1.,
            ww - 2.,
            hh - 2.,
            10.,
            c(if active { 0x304149 } else { 0x252f3b }),
        );
        if state.list {
            s.folder(xx + 13., yy + 9., c(col));
            s.text(xx + 77., yy + 24., name, 14., true, white);
            s.text(xx + 77., yy + 42., sub, 11., false, muted);
            s.text(xx + ww - 48., yy + 34., ">", 18., false, muted);
        } else {
            s.folder(xx + 16., yy + 20., c(col));
            s.text(xx + 77., yy + 39., name, 15., true, white);
            s.text(xx + 77., yy + 63., sub, 11., false, muted);
        }
    }
    s.rect(x + 198., y + h - 43., w - 222., 1., c(0x343e48));
    s.text(
        x + 198.,
        y + h - 20.,
        &format!("Inicio / {} · 4 bibliotecas", sections[state.section]),
        11.,
        false,
        muted,
    );
}
fn app_preview(s: &mut Scene, r: Rect, app: App, state: &Shell, accent: Col) {
    let (x, y, w, h) = xy(r);
    let white = c(0xecf0f4);
    let muted = c(0xb4bfca);
    match app {
        App::Library => library(s, r, state, accent),
        App::Launcher => {
            s.text(x + 28., y + 93., "Aplicaciones", 27., true, white);
            s.text(
                x + 28.,
                y + 119.,
                "Selecciona una vista de laboratorio.",
                13.,
                false,
                muted,
            );
            for i in 1..7 {
                let ww = (r.w - 56) / 3;
                let xx = x + 28. + ((i - 1) % 3) as f32 * ww as f32;
                let yy = y + 144. + ((i - 1) / 3) as f32 * 114.;
                s.glass_round(xx, yy, ww as f32 - 12., 100., 12., c(0x293744));
                s.icon(
                    xx + 14.,
                    yy + 12.,
                    i as u8,
                    [
                        0x268d84, 0x31566c, 0x3b8ad3, 0x665cb5, 0x9366c7, 0x248d7a, 0x68788d,
                    ][i],
                );
                s.text(xx + 14., yy + 79., u::APPS[i].label(), 14., true, white);
            }
        }
        App::Terminal => {
            s.round(x + 24., y + 74., w - 48., h - 100., 12., c(0x10151c));
            s.text(x + 44., y + 109., "ULTRA / GRAFITO", 18., true, accent);
            s.text(
                x + 44.,
                y + 144.,
                "Shell de muestra · no ejecuta comandos",
                13.,
                false,
                muted,
            );
            s.text(
                x + 44.,
                y + 189.,
                &format!("> espacio {:02}", state.active + 1),
                15.,
                true,
                white,
            );
            s.text(x + 44., y + 221., "> renderer Vulkan", 15., false, accent);
            s.text(
                x + 44.,
                y + 253.,
                "> estado de ventana activo",
                15.,
                false,
                muted,
            );
            s.round(x + 44., y + 277., 9., 18., 2., accent);
        }
        App::Monitor => {
            s.text(x + 28., y + 95., "Equipo", 27., true, white);
            s.text(
                x + 28.,
                y + 122.,
                "Telemetría pendiente de conexión al sistema.",
                13.,
                false,
                muted,
            );
            for (i, (title, detail)) in [
                ("CPU", "Sin lectura"),
                ("RAM", "Sin lectura"),
                ("GPU / VRAM", "Sin lectura"),
                ("Presentación", "KMS aislado"),
            ]
            .into_iter()
            .enumerate()
            {
                let xx = x + 28. + (i % 2) as f32 * (w - 70.) / 2.;
                let yy = y + 157. + (i / 2) as f32 * 124.;
                s.glass_round(xx, yy, (w - 90.) / 2., 110., 11., c(0x26323d));
                s.text(xx + 16., yy + 31., title, 15., true, white);
                s.text(xx + 16., yy + 58., detail, 13., false, muted);
                s.round(xx + 16., yy + 78., (w - 154.) / 2., 5., 2., c(0x455560));
            }
        }
        _ => {
            s.text(x + 28., y + 96., app.label(), 28., true, white);
            s.text(
                x + 28.,
                y + 125.,
                "Vista de laboratorio · aplicación aún no conectada",
                13.,
                false,
                muted,
            );
            s.glass_round(x + 28., y + 163., w - 56., 170., 15., c(0x252e39));
            s.icon(
                x + 53.,
                y + 190.,
                if app == App::Editor { 4 } else { 3 },
                0x665cb5,
            );
            s.text(
                x + 116.,
                y + 210.,
                if app == App::Editor {
                    "Editor de texto"
                } else {
                    "Sesión del navegador"
                },
                20.,
                true,
                white,
            );
            s.text(
                x + 116.,
                y + 243.,
                "La sesión real permanece aislada.",
                13.,
                false,
                muted,
            );
        }
    }
}
fn compact(s: &mut Scene, r: Rect, app: App, accent: Col) {
    let (x, y, w, h) = xy(r);
    let white = c(0xecf0f4);
    let muted = c(0xb4bfca);
    s.text(x + 24., y + 94., app.label(), 24., true, white);
    s.text(x + 24., y + 120., "Vista compacta · LAB", 12., false, muted);
    if app == App::Library {
        for (i, (name, col)) in [
            ("Documentos", 0x76b4e9),
            ("Proyectos", 0xab91e6),
            ("Juegos", 0x7bd3ba),
            ("Recursos", 0xe5b979),
        ]
        .into_iter()
        .enumerate()
        {
            let ww = (w - 62.) / 2.;
            let xx = x + 24. + (i % 2) as f32 * (ww + 14.);
            let yy = y + 140. + (i / 2) as f32 * 65.;
            s.glass_round(xx, yy, ww, 56., 9., c(0x26333f));
            s.round(xx + 10., yy + 12., 27., 29., 6., c(col));
            s.text(xx + 48., yy + 34., name, 13., true, white);
        }
    } else if app == App::Terminal {
        s.round(x + 24., y + 141., w - 48., h - 164., 9., c(0x10151c));
        s.text(x + 40., y + 177., "> renderer Vulkan", 14., true, accent);
        s.text(x + 40., y + 206., "> ventana acomodada", 13., false, muted);
    } else {
        s.glass_round(x + 24., y + 140., w - 48., h - 164., 10., c(0x26333f));
        s.text(x + 40., y + 175., "Aplicación de muestra", 15., true, white);
        s.text(
            x + 40.,
            y + 200.,
            "Sin conexión a la sesión real.",
            12.,
            false,
            muted,
        );
    }
}
fn overview(s: &mut Scene, state: &Shell, accent: Col) {
    let (x, y, w, h) = xy(u::WINDOW_LIST);
    let white = c(0xecf0f4);
    let muted = c(0xaeb7c3);
    s.glass_round(x, y, w, h, 16., c(0x53616b));
    s.glass_round(x + 1., y + 1., w - 2., h - 2., 15., c(0x1c252e));
    s.text(x + 18., y + 29., "Gestor de ventanas", 19., true, white);
    let entries = state.window_entries();
    s.text(
        x + 18.,
        y + 48.,
        &format!(
            "Espacio {:02}  /  {} abiertas",
            state.active + 1,
            entries.len()
        ),
        12.,
        false,
        muted,
    );
    if entries.is_empty() {
        s.center(
            x + w / 2.,
            y + 187.,
            "Sin ventanas en este espacio",
            15.,
            false,
            muted,
        );
    }
    for (i, (win, status)) in entries.into_iter().enumerate() {
        let (rx, ry, rw, rh) = xy(u::window_row(i));
        let (label, col, bg) = match status {
            u::WindowStatus::Focused => ("En foco", accent, 0x30474a),
            u::WindowStatus::Visible => ("Visible", muted, 0x28343f),
            u::WindowStatus::Grouped => ("Agrupada", c(0xf5d39a), 0x403629),
            u::WindowStatus::Minimized => ("Minimizada", c(0xb7a0e8), 0x332e41),
        };
        s.round(rx, ry, rw, rh, 9., c(bg));
        s.circle(rx + 17., ry + 21., 4., col);
        s.text(rx + 33., ry + 26., win.app.label(), 14., true, white);
        s.text(rx + rw - 138., ry + 26., label, 13., true, col);
        s.text(rx + rw - 26., ry + 26., ">", 14., true, col);
    }
    s.text(
        x + 18.,
        y + h - 20.,
        "Selecciona para recuperar  /  Esc para salir",
        12.,
        false,
        muted,
    );
}
// Transform only affected surface geometry. Hit regions remain in the final
// state; this is an event-time diagnostic, not a live input scheduler.
fn transform_window(vertices: &mut [Vertex], final_rect: Rect, old_rect: Option<Rect>, t: f32) {
    if t >= 1. {
        return;
    }
    let (x, y, w, h) = xy(final_rect);
    let (ox, oy, ow, oh) = old_rect.map_or((x + w * 0.025, y + h * 0.025, w * 0.95, h * 0.95), xy);
    let mix = |a: f32, b: f32| a + (b - a) * t;
    let (nx, ny, nw, nh) = (mix(ox, x), mix(oy, y), mix(ow, w), mix(oh, h));
    for v in vertices {
        let px = (v.pos[0] + 1.) * W / 2.;
        let py = (v.pos[1] + 1.) * H / 2.;
        v.pos = [
            (nx + (px - x) * nw / w) * 2. / W - 1.,
            (ny + (py - y) * nh / h) * 2. / H - 1.,
        ];
        if old_rect.is_none() {
            v.color[3] *= 0.25 + 0.75 * t;
        }
    }
}
#[cfg(test)]
fn build_shell(state: &Shell, motion: Option<MotionFrame>, clock: &str) -> Scene {
    build_shell_transition(state, None, motion, clock)
}
pub fn build_shell_transition(
    state: &Shell,
    previous: Option<&Shell>,
    motion: Option<MotionFrame>,
    clock: &str,
) -> Scene {
    let mut scene = Scene::new(state.effective_glass());
    render_shell_into(&mut scene, state, previous, motion, clock);
    scene
}
pub fn render_shell_into(
    s: &mut Scene,
    state: &Shell,
    previous: Option<&Shell>,
    motion: Option<MotionFrame>,
    clock: &str,
) {
    s.reset(state.effective_glass());
    let accent = c(u::ACCENTS[state.accent]);
    let white = c(0xecefF4);
    let muted = c(0xaeb7c3);
    if state.prisma {
        super::prisma::wallpaper(s, state, previous, motion);
    } else {
        s.gradient(0., 0., W, H, c(0x171c25), c(0x080c12));
        // Subdued architectural folds, one inexpensive geometry layer per facet.
        s.quad(
            [[0., 0.], [810., 0.], [1280., 468.], [0., 330.]],
            [c(0x172731), c(0x23354a), c(0x202334), c(0x111820)],
        );
        s.quad(
            [[0., 490.], [660., 142.], [1280., 370.], [1280., 720.]],
            [c(0x14272c), c(0x263e42), c(0x2f2947), c(0x0b1018)],
        );
        s.quad(
            [[0., 640.], [890., 330.], [1280., 498.], [1280., 720.]],
            [c(0x0d131c), c(0x252d40), c(0x151a28), c(0x0a0e14)],
        );
        s.line([0., 640.], [890., 330.], 1., a(accent, 0.24));
    }
    s.background_end=s.vertices.len() as u32;
    if !state.full() {
        let start=s.vertices.len() as u32;
        // Full strip remains opaque, preserving maximized edge behavior.
        // Compact groups are inset rather than moving any existing hit region.
        s.rect(0.,0.,W,40.,c(0x10151d));
        s.rect(0.,39.,W,1.,c(0x28303b));
        chrome_capsule(s,Rect::new(12,5,119,30),c(0x171d27),c(0x292f3a),9.);
        if state.prisma {super::prisma::brand(s,super::prisma::hue(state));}
        else{
            s.round(17.,8.,24.,24.,7.,c(0x27363d));s.center(29.,25.,"G",15.,true,accent);
        }
        s.text(51.,25.,"Grafito",15.,true,white);
        s.text(144.,25.,"Escritorio",12.,false,muted);
        let menu_hot=chrome_hover(state,u::WINDOWS_MENU);
        if state.window_menu||menu_hot{
            chrome_capsule(s,u::WINDOWS_MENU,c(0x242b37),if state.window_menu{a(accent,0.48)}else{c(0x3b4653)},8.);
        }
        s.text(226.,25.,&state.real_status.map(|r|format!("Ventanas {}",r.windows)).unwrap_or_else(||"Ventanas".into()),
            12.,state.window_menu,if state.window_menu{accent}else{muted});

        chrome_capsule(s,Rect::new(325,5,88,30),c(0x151a22),c(0x2b3441),9.);
        s.center(369.,25.,clock,14.,true,white);
        chrome_capsule(s,Rect::new(427,5,340,30),c(0x121720),c(0x2c3440),10.);
        for i in 0..9{
            let rr=u::workspace_rect(i);let (x,y,w,h)=xy(rr);
            let active=i==state.active as usize;
            let occupied=state.occupied(i);
            let hot=chrome_hover(state,rr);
            if active||hot{
                s.round(x,y,w,h,7.,c(if active{0x24333c}else{0x212835}));
            }
            s.center(x+w/2.,y+15.,&format!("{:02}",i+1),11.,active,
                if active{accent}else if occupied{white}else{c(0x8793a2)});
            if active{
                s.round(x+8.,y+h-4.,w-16.,2.,1.,accent);
            }else if occupied{
                s.circle(x+w/2.,y+h-3.,1.6,c(0xa49ac6));
            }
        }
        // Only actual system readings are shown here; unknowns stay explicit.
        if let Some(r)=state.real_status{
            chrome_capsule(s,Rect::new(780,6,106,28),c(0x171d27),c(0x2b3441),8.);
            let text=match(r.cpu,r.ram_mib){
                (Some(cpu),Some(ram))=>format!("{}% · {}M",cpu,ram),
                (None,Some(ram))=>format!("CPU -- · {}M",ram),
                _=>"CPU/RAM --".into(),
            };
            s.center(833.,24.,&text,10.,true,muted);
        }else if state.stacked_count()>0{
            chrome_capsule(s,u::STACK_BADGE,c(0x312a21),c(0x584431),8.);
            s.center(833.,24.,&format!("+{} agrupadas",state.stacked_count()),11.,true,c(0xf5d39a));
        }
        chrome_capsule(s,Rect::new(898,6,166,28),c(0x171d27),c(0x2b3441),8.);
        s.center(941.,24.,&state.physical_mode.map(|(w,h,_)|format!("{w}x{h}")).unwrap_or_else(||"VULKAN".into()),10.,true,accent);
        s.rect(990.,13.,1.,14.,c(0x3b4554));
        s.center(1027.,25.,&state.physical_mode.map(|(_,_,hz)|format!("{hz} Hz")).unwrap_or_else(||if state.gaming{"JUEGO".into()}else{"LAB".into()}),11.,true,muted);
        s.circle(1085.,20.,3.,accent);s.text(1096.,25.,"ULTRA",11.,true,white);
        let (px,py,pw,_)=xy(u::PANEL_BUTTON);
        let controls_hot=chrome_hover(state,u::PANEL_BUTTON);
        chrome_capsule(s,u::PANEL_BUTTON,c(if state.panel{0x23343b}else if controls_hot{0x242b37}else{0x171d27}),
            if state.panel{a(accent,0.5)}else{c(0x35404d)},9.);
        // Two tiny sliders are an explicit controls glyph, not another action.
        let fg=if state.panel{accent}else{muted};
        s.line([px+11.,py+11.],[px+24.,py+11.],1.2,fg);
        s.circle(px+15.,py+11.,2.0,fg);
        s.line([px+11.,py+18.],[px+24.,py+18.],1.2,fg);
        s.circle(px+20.,py+18.,2.0,fg);
        s.center(px+pw/2.+10.,py+20.,"Controles",11.,true,if state.panel{accent}else{white});
        s.top_range=(start,s.vertices.len() as u32-start);
    }
    let visible = state.layout_view();
    let transition = motion.filter(|f| f.opacity < 1. && !state.reduced && !state.gaming);
    let old_view = previous
        .filter(|p| p.active == state.active)
        .map(|p| p.layout_view())
        .unwrap_or_default();
    // Departing windows remain visual during the transition only. They no
    // longer receive hit tests, and are never part of the final scene.
    if let Some((f, old_state)) = transition.zip(previous.filter(|p| p.active == state.active)) {
        let entries = state.window_entries();
        for (win, r) in &old_view {
            let status = entries
                .iter()
                .find(|(w, _)| w.app == win.app)
                .map(|(_, status)| *status);
            if status.is_some() && status != Some(u::WindowStatus::Minimized) {
                continue;
            }
            let start = s.vertices.len();
            window_frame(
                s,
                *r,
                win.app,
                accent,
                if old_state.focused(win.app) && !win.maximized {
                    1.
                } else {
                    0.
                },
            );
            if r.w >= 740 && r.h >= 500 {
                app_preview(s, *r, win.app, old_state, accent);
            } else {
                compact(s, *r, win.app, accent);
            }
            let dest = if status == Some(u::WindowStatus::Minimized) {
                let index = u::APPS.iter().position(|app| *app == win.app).unwrap();
                u::dock_rect(index)
            } else {
                Rect::new(r.x + r.w / 16, r.y + r.h / 16, r.w * 7 / 8, r.h * 7 / 8)
            };
            transform_window(&mut s.vertices[start..], *r, Some(dest), 1. - f.opacity);
            for v in &mut s.vertices[start..] {
                v.color[3] *= 1. - f.opacity;
            }
        }
    }
    if !visible.is_empty() {
        for (win, r) in visible {
            let start = s.vertices.len();
            let current_focus = if state.focused(win.app) && !win.maximized {
                1.
            } else {
                0.
            };
            let focus = transition
                .and_then(|f| {
                    previous.map(|p| {
                        let old_focus =
                            if p.active == state.active && p.focused(win.app) && !p.full() {
                                1.
                            } else {
                                0.
                            };
                        old_focus + (current_focus - old_focus) * f.opacity
                    })
                })
                .unwrap_or(current_focus);
            window_frame(s, r, win.app, accent, focus);
            if r.w >= 740 && r.h >= 500 {
                app_preview(s, r, win.app, state, accent);
            } else {
                compact(s, r, win.app, accent);
            }
            if let Some(f) = transition.filter(|_| previous.is_some()) {
                let old = old_view
                    .iter()
                    .find(|(w, _)| w.app == win.app)
                    .map(|(_, r)| *r);
                if old != Some(r) {
                    transform_window(&mut s.vertices[start..], r, old, f.opacity);
                }
            }
        }
    } else if state.prisma {
        let start=s.vertices.len() as u32;
        super::prisma::empty(s, state, accent);
        s.empty_range=(start,s.vertices.len() as u32-start);
    } else {
        let start=s.vertices.len() as u32;
        s.center(
            640.,
            310.,
            &format!("Espacio {:02}", state.active + 1),
            36.,
            true,
            white,
        );
        s.center(
            640.,
            347.,
            "Selecciona una aplicación en el dock.",
            15.,
            false,
            muted,
        );
        s.empty_range=(start,s.vertices.len() as u32-start);
    }
    if state.panel {
        center_panel(
            s,
            state,
            accent,
            motion.filter(|_| previous.is_some_and(|p| !p.panel)),
        );
    }
    if !state.full() {
        let start=s.vertices.len() as u32;
        let (dx, dy, dw, dh) = xy(u::DOCK);
        let glass=s.glass;s.glass=false; // Dock has its own restrained matte material.
        // The visual tray is 59px high within the unchanged 65px action band.
        // A shallow black shadow and one fine rim are cheap geometry, not blur.
        s.round(dx+2.,dy+5.,dw-4.,dh-4.,18.,a(c(0x000000),0.34));
        s.round(dx,dy+3.,dw,dh-6.,18.,c(0x353d49));
        s.round(dx+1.,dy+4.,dw-2.,dh-8.,17.,c(0x10141c));
        s.rect(dx+24.,dy+4.,dw-48.,1.,a(c(0x8a96ad),0.18));
        let hover = state.hovered();
        let entries = state.window_entries();
        for i in 0..7 {
            let real=state.real_status.map(|r|r.dock[i]);
            let focused=real.map_or_else(||state.focused(u::APPS[i]),|r|r.focused);
            let (x, y, _, _) = xy(u::dock_rect(i));
            let lift = if hover == Some(i) {
                if state.reduced || state.gaming {
                    0.
                } else {
                    transition.map_or(5., |f| f.dock_lift)
                }
            } else {
                0.
            };
            let hot=hover==Some(i);
            let present=real.map_or_else(||entries.iter().any(|(w,_)|w.app==u::APPS[i]),|r|r.count>0);
            let tint=c([0x8dd4cc,0xc6d4e5,0xa4b8e4,0xc5b3e7,0xbcb3df,0x9ec9b9,0xc2cbd8][i]);
            if focused||hot||present{
                s.round(x+2.,y-lift+2.,39.,39.,11.,if focused{a(accent,0.65)}else{c(0x333e4e)});
                s.round(x+3.,y-lift+3.,37.,37.,10.,c(if hot{0x252c38}else{0x151921}));
            }
            dock_symbol(s,x,y-lift,i,if focused{accent}else{tint});
            let status = if let Some(r)=real{
                if r.focused{Some(u::WindowStatus::Focused)}
                else if r.count==0{None}
                else if r.minimized==r.count{Some(u::WindowStatus::Minimized)}
                else{Some(u::WindowStatus::Visible)}
            }else{entries.iter().find(|(w,_)|w.app==u::APPS[i]).map(|(_,status)|*status)};

            let (detail, indicator) = match status {
                Some(u::WindowStatus::Focused) => ("En foco", accent),
                Some(u::WindowStatus::Visible) => ("En ejecución", muted),
                Some(u::WindowStatus::Grouped) => ("Agrupada", c(0xf5d39a)),
                Some(u::WindowStatus::Minimized) => ("Minimizada", c(0xb7a0e8)),
                None if i == 6 && state.panel => ("Abierto", accent),
                None => ("Abrir", muted),
            };
            match status {
                Some(u::WindowStatus::Focused) => {
                    s.round(x+13.5,dy+55.,16.,3.,1.5,indicator)
                }
                Some(u::WindowStatus::Minimized) => {
                    s.circle(x+21.5,dy+56.5,3.,indicator);
                    s.circle(x+21.5,dy+56.5,1.5,c(0x10141c));
                }
                Some(_) => s.circle(x+21.5,dy+56.5,2.2,indicator),
                None if i == 6 && state.panel => s.circle(x+21.5,dy+56.5,2.2,indicator),
                _ => {}
            }
            if let Some(r)=real.filter(|r|r.count>1){
                let count=if r.count>9{"9+".into()}else{r.count.to_string()};
                s.round(x+29.,y-lift-3.,16.,14.,5.,c(0x3b324c));
                s.center(x+37.,y-lift+7.,&count,9.,true,c(0xe0d2f7));
            }
            if hover == Some(i) {
                let label = u::APPS[i].label();
                let tw = s
                    .text_width(label, 13., true)
                    .max(s.text_width(detail, 11., false))
                    + 30.;
                s.round(x + 21.5 - tw / 2., dy - 56., tw, 48., 10., c(0x3a4657));
                s.round(x + 22.5 - tw / 2., dy - 55., tw - 2., 46., 9., c(0x10151e));
                s.center(x + 21.5, dy - 36., label, 13., true, white);
                s.center(x + 21.5, dy - 19., detail, 11., false, indicator);
            }
        }
        s.rect(dx+69.,dy+19.,1.,24.,c(0x394454));
        s.rect(dx+287.,dy+19.,1.,24.,c(0x394454));
        s.glass=glass;
        s.dock_range=(start,s.vertices.len() as u32-start);
    }
    if let Some((f, old)) = transition.zip(previous.filter(|p| p.active == state.active)) {
        if old.window_menu && !state.window_menu && !state.full() {
            let start = s.vertices.len();
            overview(s, old, accent);
            for v in &mut s.vertices[start..] {
                v.pos[1] -= 12. * f.opacity * 2. / H;
                v.color[3] *= 1. - f.opacity;
            }
        }
    }
    if state.window_menu && !state.full() {
        let start = s.vertices.len();
        overview(s, state, accent);
        if let Some(f) = transition.filter(|_| previous.is_some_and(|p| !p.window_menu)) {
            for v in &mut s.vertices[start..] {
                v.pos[1] -= f.panel_y * 2. / H;
                v.color[3] *= f.opacity;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn same(a: &Scene, b: &Scene) -> bool {
        a.vertices.len() == b.vertices.len()
            && a.vertices
                .iter()
                .zip(&b.vertices)
                .all(|(x, y)| x.pos == y.pos && x.color == y.color && x.uv == y.uv)
    }
    #[test]
    fn graphite_chrome_keeps_shared_hitboxes_and_mesh_budget(){
        let mut state=Shell::empty();state.prisma=true;state.panel=false;
        let mut scene=build_shell(&state,None,"19:31");
        assert!(scene.top_range.1>0&&scene.dock_range.1>0);
        assert!(scene.top_range.1<40_000&&scene.dock_range.1<20_000);
        assert!(scene.vertices.len()<300_000);
        for scale in [1.,1.5,2.]{
            scene.set_raster_scale(scale);render_shell_into(&mut scene,&state,None,None,"19:31");
            assert!(scene.vertices.len()<300_000);
            assert!(scene.vertices.iter().all(|v|v.pos.iter().all(|x|x.is_finite())&&v.color.iter().all(|x|x.is_finite())));
        }
        for i in 0..9{let r=u::workspace_rect(i);state.dispatch(u::Event::Click(r.x+r.w/2,r.y+r.h/2));assert_eq!(state.active as usize,i);}
        for i in 0..7{
            let r=u::dock_rect(i);state.dispatch(u::Event::Move(r.x+r.w/2,r.y+r.h/2));
            assert_eq!(state.hovered(),Some(i));
            let hovered=build_shell(&state,None,"19:31");assert!(hovered.dock_range.1>0&&hovered.dock_range.1<20_000);
        }
        let p=u::PANEL_BUTTON;state.dispatch(u::Event::Click(p.x+p.w/2,p.y+p.h/2));assert!(state.panel);
    }
    #[test]
    fn retained_scene_reuses_glyphs_and_preserves_pixels() {
        let mut state = Shell::default();
        let mut retained = build_shell(&state, None, "19:31");
        let capacity = retained.vertices.capacity();
        let d = u::dock_rect(1);
        state.dispatch(u::Event::Click(d.x + 2, d.y + 2));
        render_shell_into(&mut retained, &state, None, None, "19:31");
        let cold = build_shell(&state, None, "19:31");
        assert!(same(&retained, &cold));
        assert!(retained.vertices.capacity() >= capacity);
        assert!(retained.glyph_stats.misses < cold.glyph_stats.misses);
        render_shell_into(&mut retained, &state, None, None, "19:31");
        assert_eq!(retained.glyph_stats.misses, 0);
        assert!(same(&retained, &cold));
    }
    #[test]
    fn minimize_and_menu_exit_settle_exactly() {
        let mut old = Shell::default();
        old.dispatch(u::Event::TogglePanel);
        let r = old.rect();
        let mut state = old.clone();
        state.dispatch(u::Event::Click(r.x + 40, r.y + 20));
        assert!(state.window().is_none());
        let final_scene = build_shell(&state, None, "19:31");
        let mid = build_shell_transition(
            &state,
            Some(&old),
            Some(crate::motion::sample(80, false)),
            "19:31",
        );
        assert!(mid.vertices.len() > final_scene.vertices.len() && mid.vertices.len() < 300000);
        assert!(same(
            &build_shell_transition(
                &state,
                Some(&old),
                Some(crate::motion::sample(240, false)),
                "19:31"
            ),
            &final_scene
        ));
        let mut next = old.clone();
        next.dispatch(u::Event::ToggleWindows);
        let mut closed = next.clone();
        closed.dispatch(u::Event::Escape);
        let final_scene = build_shell(&closed, None, "19:31");
        let mid = build_shell_transition(
            &closed,
            Some(&next),
            Some(crate::motion::sample(80, false)),
            "19:31",
        );
        assert!(mid.vertices.len() > final_scene.vertices.len());
        assert!(same(
            &build_shell_transition(
                &closed,
                Some(&next),
                Some(crate::motion::sample(240, false)),
                "19:31"
            ),
            &final_scene
        ));
    }
    #[test]
    fn targeted_transition_final_exact_and_reduced() {
        let old = Shell::default();
        let mut s = old.clone();
        s.dispatch(u::Event::Snap(5));
        let final_scene = build_shell(&s, None, "19:31");
        let start = build_shell_transition(
            &s,
            Some(&old),
            Some(crate::motion::sample(0, false)),
            "19:31",
        );
        assert!(!same(&start, &final_scene));
        assert!(same(
            &build_shell_transition(
                &s,
                Some(&old),
                Some(crate::motion::sample(240, false)),
                "19:31"
            ),
            &final_scene
        ));
        assert!(same(
            &build_shell_transition(
                &s,
                Some(&old),
                Some(crate::motion::sample(0, true)),
                "19:31"
            ),
            &final_scene
        ));
        let mut next = old.clone();
        next.dispatch(u::Event::ToggleWindows);
        let settled = build_shell(&next, None, "19:31");
        let mid = build_shell_transition(
            &next,
            Some(&old),
            Some(crate::motion::sample(100, false)),
            "19:31",
        );
        assert!(!same(&mid, &settled));
        assert_eq!(mid.vertices.len(), settled.vertices.len());
        let plain = build_shell(&old, None, "19:31");
        // Wallpaper and unchanged window geometry stay in place.
        assert_eq!(mid.vertices[0].pos, plain.vertices[0].pos);
    }
    #[test]
    fn rendered_state_changes_and_mesh_bounded() {
        let mut st = Shell::default();
        let a = build_shell(&st, None, "19:04");
        st.dispatch(u::Event::Click(1100, 150));
        let b = build_shell(&st, None, "19:04");
        assert!(a.vertices.iter().any(|v| v.uv != [u16::MAX; 2]));
        assert!(b.vertices.iter().all(|v| v.uv == [u16::MAX; 2]));
        for v in [&a, &b] {
            assert!(v.vertices.len() > 1000 && v.vertices.len() < 300000);
            assert!(v
                .vertices
                .iter()
                .all(|v| v.pos.iter().all(|p| p.is_finite())));
        }
    }
}
