// SPDX-License-Identifier: GPL-2.0-only
//! Backend-independent, bounded shell preview state and shared hit geometry.
//! No commands, no host I/O; a future session adapter must authorize effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Launcher,
    Terminal,
    Library,
    Browser,
    Editor,
    Monitor,
    Settings,
}
pub const APPS: [App; 7] = [
    App::Launcher,
    App::Terminal,
    App::Library,
    App::Browser,
    App::Editor,
    App::Monitor,
    App::Settings,
];
impl App {
    pub fn label(self) -> &'static str {
        match self {
            Self::Launcher => "Aplicaciones",
            Self::Terminal => "Terminal",
            Self::Library => "Biblioteca",
            Self::Browser => "Navegador",
            Self::Editor => "Editor",
            Self::Monitor => "Equipo",
            Self::Settings => "Ajustes",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}
impl Rect {
    pub const fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: u16, y: u16) -> bool {
        x >= self.x && y >= self.y && x - self.x < self.w && y - self.y < self.h
    }
}
pub const PANEL: Rect = Rect::new(866, 64, 382, 552);
pub const WINDOWS_MENU: Rect = Rect::new(213, 5, 100, 30);
pub const STACK_BADGE: Rect = Rect::new(780, 7, 106, 26);
pub const WINDOW_LIST: Rect = Rect::new(780, 46, 470, 420);
pub fn window_row(i: usize) -> Rect {
    Rect::new(792, 104 + i as u16 * 47, 446, 42)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowStatus {
    Focused,
    Visible,
    Grouped,
    Minimized,
}
pub const PANEL_BUTTON: Rect = Rect::new(1154, 5, 110, 30);
pub const DOCK: Rect = Rect::new(404, 640, 472, 65);
pub const MUTE: Rect = Rect::new(886, 126, 164, 62);
pub const GAME: Rect = Rect::new(1062, 126, 166, 62);
pub const NETWORK: Rect = Rect::new(886, 200, 164, 62);
pub const REDUCED: Rect = Rect::new(1062, 200, 166, 62);
pub const VOLUME: Rect = Rect::new(890, 305, 334, 20);
pub const BRIGHTNESS: Rect = Rect::new(890, 375, 334, 20);
pub const THEME: Rect = Rect::new(886, 426, 342, 34);
pub const ACCENTS: [u32; 5] = [0x75ddce, 0x8bbef0, 0xb7a0e8, 0xe5b979, 0xf27475];
pub fn accent_rect(i: usize) -> Rect {
    Rect::new(886 + i as u16 * 69, 488, 60, 31)
}
pub fn workspace_rect(i: usize) -> Rect {
    Rect::new(436 + i as u16 * 36, 8, 31, 24)
}
/// The seven lab previews retain their IDs. The real Games launcher sits
/// between the editor and system tools, without inventing a preview window.
pub fn dock_rect(i: usize) -> Rect {
    const LEFT: [u16; ultra_compositor_core::dock::SLOTS] = [418, 484, 538, 592, 646, 770, 824, 700];
    Rect::new(LEFT[i], 649, 43, 43)
}
pub fn dock_at(x: u16, y: u16) -> Option<usize> {
    if !DOCK.contains(x,y) { return None; }
    (0..ultra_compositor_core::dock::SLOTS).find(|&i|dock_rect(i).contains(x,y))
}
pub fn workspace_at(x: u16, y: u16) -> Option<usize> {
    (0..9).find(|&i|workspace_rect(i).contains(x,y))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub app: App,
    pub shown: bool,
    pub maximized: bool,
    pub placement: Option<u8>,
    pub order: u32,
    pub created: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Click(u16, u16),
    Move(u16, u16),
    Workspace(u8),
    Snap(u8),
    MoveFocused(u8),
    Escape,
    TogglePanel,
    ToggleWindows,
    Cycle,
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct RealStatus{
    pub occupied:u16,pub windows:u8,pub visible:u8,pub minimized:u8,
    pub cpu:Option<u8>,pub ram_mib:Option<u32>,pub dock:[ultra_compositor_core::dock::DockStatus;ultra_compositor_core::dock::SLOTS]
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub active: u8,
    pub windows: [[Option<Window>; 7]; 9],
    focus: [Option<usize>; 9],
    sequence: u32,
    pub panel: bool,
    pub window_menu: bool,
    pub volume: u16,
    pub brightness: u16,
    pub muted: bool,
    pub network: bool,
    pub gaming: bool,
    pub reduced: bool,
    pub glass: bool,
    pub prisma: bool,
    pub accent: usize,
    pub list: bool,
    pub section: usize,
    pub pointer: Option<(u16, u16)>,
    pub changes: u32,
    pub physical_mode: Option<(u16,u16,u32)>,
    pub real_status:Option<RealStatus>,
}
impl Default for Shell {
    fn default() -> Self {
        let mut windows = [[None; 7]; 9];
        windows[0][2] = Some(Window {
            app: App::Library,
            shown: true,
            maximized: false,
            placement: None,
            order: 1,
            created: 1,
        });
        Self {
            active: 0,
            windows,
            focus: [Some(2), None, None, None, None, None, None, None, None],
            sequence: 1,
            panel: true,
            window_menu: false,
            volume: 65,
            brightness: 80,
            muted: false,
            network: true,
            gaming: false,
            reduced: false,
            glass: true,
            prisma: false,
            accent: 0,
            list: false,
            section: 0,
            pointer: None,
            changes: 0,
            physical_mode: None,
            real_status:None,
        }
    }
}
impl Shell {
    pub fn empty() -> Self {
        Self {
            windows: [[None; 7]; 9],
            focus: [None; 9],
            sequence: 0,
            ..Self::default()
        }
    }
    fn row(&self) -> &[Option<Window>; 7] {
        &self.windows[self.active as usize]
    }
    pub fn window(&self) -> Option<Window> {
        self.focus[self.active as usize].and_then(|i| self.row()[i])
    }
    pub fn full(&self) -> bool {
        self.window().is_some_and(|w| w.shown && w.maximized)
    }
    pub fn occupied(&self, n: usize) -> bool {
        self.real_status.map_or_else(||self.windows[n].iter().any(Option::is_some),|r|r.occupied&(1u16<<n)!=0)
    }
    #[cfg(test)]
    pub fn app_open(&self, app: App) -> bool {
        self.row().iter().flatten().any(|w| w.app == app)
    }
    pub fn focused(&self, app: App) -> bool {
        self.window().is_some_and(|w| w.shown && w.app == app)
    }
    pub fn window_entries(&self) -> Vec<(Window, WindowStatus)> {
        let visible = self.visible();
        let mut windows: Vec<_> = self.row().iter().flatten().copied().collect();
        windows.sort_by_key(|w| w.created);
        windows
            .into_iter()
            .map(|w| {
                let status = if !w.shown {
                    WindowStatus::Minimized
                } else if self.focused(w.app) {
                    WindowStatus::Focused
                } else if visible.iter().any(|v| v.app == w.app) {
                    WindowStatus::Visible
                } else {
                    WindowStatus::Grouped
                };
                (w, status)
            })
            .collect()
    }
    pub fn shown_count(&self) -> usize {
        self.row().iter().flatten().filter(|w| w.shown).count()
    }
    pub fn layout_view(&self) -> Vec<(Window, Rect)> {
        if self.full() {
            return self
                .window()
                .map(|w| (w, Rect::new(0, 0, 1280, 720)))
                .into_iter()
                .collect();
        }
        let mut all = self
            .row()
            .iter()
            .flatten()
            .filter(|w| w.shown)
            .copied()
            .collect::<Vec<_>>();
        all.sort_by_key(|w| w.created);
        if all.is_empty() {
            return Vec::new();
        }
        if all.len() == 1 && all[0].placement.is_none() {
            let r = if self.panel {
                Rect::new(42, 64, 796, 552)
            } else {
                Rect::new(140, 72, 1000, 536)
            };
            return vec![(all[0], r)];
        }
        let mut desktop = ultra_compositor_core::Desktop::default();
        let ws = ultra_compositor_core::Workspace::new(1).unwrap();
        let id_for = |w: Window| APPS.iter().position(|a| *a == w.app).unwrap() as u64 + 1;
        for w in &all {
            let id = id_for(*w);
            desktop.map(id, ws).unwrap();
            if let Some(p) = w.placement {
                desktop
                    .set_mode(
                        id,
                        ultra_compositor_core::Mode::Snapped(
                            ultra_compositor_core::SnapPosition::new(p).unwrap(),
                        ),
                    )
                    .unwrap();
            }
        }
        let mut recent = all.clone();
        recent.sort_by_key(|w| w.order);
        for w in recent {
            desktop.focus(id_for(w)).unwrap();
        }
        if let Some(w) = self.window().filter(|w| w.shown) {
            desktop.focus(id_for(w)).unwrap();
        }
        let area = if self.panel {
            ultra_compositor_core::Rect::new(42, 64, 796, 552)
        } else {
            ultra_compositor_core::Rect::new(0, 40, 1280, 600)
        }
        .unwrap();
        let mut placements = ultra_compositor_core::LayoutBuffer::default();
        if desktop.layout_into(area, &mut placements).is_err() {
            return Vec::new();
        }
        placements
            .iter()
            .filter_map(|p| {
                let w = all.iter().find(|w| id_for(**w) == p.id)?;
                Some((
                    *w,
                    Rect::new(
                        p.rect.x() as u16,
                        p.rect.y() as u16,
                        p.rect.width() as u16,
                        p.rect.height() as u16,
                    ),
                ))
            })
            .collect()
    }
    pub fn visible(&self) -> Vec<Window> {
        self.layout_view().into_iter().map(|(w, _)| w).collect()
    }
    pub fn stacked_count(&self) -> usize {
        if let Some(s)=self.real_status{return usize::from(s.windows.saturating_sub(s.visible).saturating_sub(s.minimized));}
        if self.full() {
            0
        } else {
            self.shown_count().saturating_sub(self.layout_view().len())
        }
    }
    pub fn rect_for(&self, w: Window) -> Rect {
        self.layout_view()
            .into_iter()
            .find(|(win, _)| win.app == w.app)
            .map(|(_, rect)| rect)
            .unwrap_or(Rect::new(0, 0, 1, 1))
    }
    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.window()
            .map(|w| self.rect_for(w))
            .unwrap_or(Rect::new(42, 64, 796, 552))
    }
    pub fn effective_glass(&self) -> bool {
        self.glass && !self.gaming && !self.reduced
    }
    pub fn hovered(&self) -> Option<usize> {
        if self.full() {
            return None;
        }
        let (x, y) = self.pointer?;
        dock_at(x,y)
    }
    fn select(&mut self, i: usize) {
        let ws = self.active as usize;
        if !self.windows[ws][i].is_some_and(|w| w.shown) {
            return;
        }
        // Do not advance ordering for a redundant focus.
        if self.focus[ws] == Some(i) {
            return;
        }
        self.sequence = self.sequence.saturating_add(1);
        self.windows[ws][i].as_mut().unwrap().order = self.sequence;
        self.focus[ws] = Some(i);
    }
    fn refocus(&mut self) {
        let ws = self.active as usize;
        self.focus[ws] = self.windows[ws]
            .iter()
            .enumerate()
            .filter_map(|(i, w)| w.filter(|w| w.shown).map(|w| (i, w.order)))
            .max_by_key(|(_, o)| *o)
            .map(|(i, _)| i);
    }
    fn open(&mut self, app: App) {
        self.window_menu = false;
        if app == App::Settings {
            self.panel = !self.panel;
            return;
        }
        let ws = self.active as usize;
        let i = APPS.iter().position(|&a| a == app).unwrap();
        if let Some(w) = self.windows[ws][i].as_mut() {
            w.shown = true;
        } else {
            self.windows[ws][i] = Some(Window {
                app,
                shown: true,
                maximized: false,
                placement: None,
                order: 0,
                created: self.sequence.saturating_add(1),
            });
        }
        self.select(i);
        if self.shown_count() > 1 {
            self.panel = false;
        }
    }
    fn snap(&mut self, n: u8) {
        self.window_menu = false;
        let ws = self.active as usize;
        let Some(i) = self.focus[ws] else { return };
        let Some(w) = self.windows[ws][i].as_mut().filter(|w| w.shown) else {
            return;
        };
        if n == 5 {
            w.maximized = true;
        } else {
            w.maximized = false;
            w.placement = Some(n);
        }
        self.panel = false;
    }
    fn move_focused(&mut self, n: u8) {
        let ws = self.active as usize;
        let Some(i) = self.focus[ws] else { return };
        let dest = n as usize;
        if dest == ws || self.windows[dest][i].is_some() {
            return;
        }
        self.windows[dest][i] = self.windows[ws][i].take();
        self.focus[dest] = Some(i);
        self.refocus();
    }
    pub fn dispatch(&mut self, event: Event) -> bool {
        let before = self.clone();
        match event {
            Event::Move(x, y) if x < 1280 && y < 720 => self.pointer = Some((x, y)),
            Event::Workspace(n) if n < 9 => {
                self.active = n;
                self.window_menu = false;
            }
            Event::Snap(n) if (1..=9).contains(&n) => self.snap(n),
            Event::MoveFocused(n) if n < 9 => {
                self.move_focused(n);
                self.window_menu = false;
            }
            Event::Escape if self.window_menu => self.window_menu = false,
            Event::Escape => {
                if self.full() && !self.panel {
                    let ws = self.active as usize;
                    if let Some(i) = self.focus[ws] {
                        self.windows[ws][i].as_mut().unwrap().maximized = false;
                    }
                }
                self.panel = false;
                self.pointer = None;
            }
            Event::TogglePanel if !self.full() => {
                self.panel = !self.panel;
                self.window_menu = false;
            }
            Event::ToggleWindows if !self.full() => self.window_menu = !self.window_menu,
            Event::Cycle => self.cycle_window(),
            Event::Click(x, y) if x < 1280 && y < 720 => self.click(x, y),
            _ => {}
        }
        let changed = *self != before;
        if changed {
            self.changes = self.changes.saturating_add(1);
        }
        changed
    }
    fn cycle_window(&mut self) {
        let ws = self.active as usize;
        if !self.full() {
            let current = self.focus[ws].unwrap_or(6);
            if let Some(i) = (1..=7)
                .map(|n| (current + n) % 7)
                .find(|i| self.windows[ws][*i].is_some_and(|w| w.shown))
            {
                self.select(i);
            }
        }
    }
    fn click(&mut self, x: u16, y: u16) {
        if !self.full()
            && (WINDOWS_MENU.contains(x, y)
                || (self.stacked_count() > 0 && STACK_BADGE.contains(x, y)))
        {
            self.window_menu = !self.window_menu;
            return;
        }
        // The overview is modal to pointer input: no accidental clicks through.
        if self.window_menu {
            if let Some((w, _)) = self
                .window_entries()
                .into_iter()
                .enumerate()
                .find(|(i, _)| window_row(*i).contains(x, y))
                .map(|(_, entry)| entry)
            {
                self.open(w.app);
            }
            self.window_menu = false;
            return;
        }
        if !self.full() && PANEL_BUTTON.contains(x, y) {
            self.panel = !self.panel;
            return;
        }
        if let Some(i) = workspace_at(x,y).filter(|_|!self.full()) {
            self.active = i as u8;
            return;
        }
        if let Some(i) = (0..7).find(|i| !self.full() && dock_rect(*i).contains(x, y)) {
            self.open(APPS[i]);
            return;
        }
        if self.panel && PANEL.contains(x, y) {
            if MUTE.contains(x, y) {
                self.muted = !self.muted;
            } else if GAME.contains(x, y) {
                self.gaming = !self.gaming;
            } else if NETWORK.contains(x, y) {
                self.network = !self.network;
            } else if REDUCED.contains(x, y) {
                self.reduced = !self.reduced;
            } else if VOLUME.contains(x, y) {
                self.volume = (((x - VOLUME.x) as u32 * 150) / (VOLUME.w - 1) as u32) as u16;
            } else if BRIGHTNESS.contains(x, y) {
                self.brightness =
                    (((x - BRIGHTNESS.x) as u32 * 100) / (BRIGHTNESS.w - 1) as u32) as u16;
            } else if THEME.contains(x, y) {
                self.glass = x < THEME.x + THEME.w / 2;
            } else if let Some(i) = (0..5).find(|i| accent_rect(*i).contains(x, y)) {
                self.accent = i;
            }
            return;
        }
        let Some(w) = self
            .visible()
            .into_iter()
            .rev()
            .find(|w| self.rect_for(*w).contains(x, y))
        else {
            return;
        };
        let r = self.rect_for(w);
        let ws = self.active as usize;
        let i = APPS.iter().position(|&a| a == w.app).unwrap();
        self.select(i);
        if Rect::new(r.x + 12, r.y + 12, 18, 26).contains(x, y) {
            self.windows[ws][i] = None;
            self.refocus();
            return;
        }
        if Rect::new(r.x + 34, r.y + 12, 18, 26).contains(x, y) {
            self.windows[ws][i].as_mut().unwrap().shown = false;
            self.refocus();
            return;
        }
        if Rect::new(r.x + 56, r.y + 12, 18, 26).contains(x, y) {
            let win = self.windows[ws][i].as_mut().unwrap();
            win.maximized = !win.maximized;
            if win.maximized {
                self.panel = false;
            }
            return;
        }
        if w.app == App::Library && r.w >= 740 && r.h >= 500 {
            if Rect::new(r.x + r.w - 108, r.y + 12, 40, 28).contains(x, y) {
                self.list = false;
            } else if Rect::new(r.x + r.w - 66, r.y + 12, 40, 28).contains(x, y) {
                self.list = true;
            } else if let Some(i) = (0..5)
                .find(|i| Rect::new(r.x + 10, r.y + 92 + *i as u16 * 44, 154, 39).contains(x, y))
            {
                self.section = i;
            } else if let Some(i) =
                (0..4).find(|i| library_item_rect(r, self.list, *i).contains(x, y))
            {
                self.section = [1, 2, 4, 3][i];
            }
        } else if w.app == App::Launcher && r.w >= 740 && r.h >= 500 {
            for i in 1..7 {
                let rr = Rect::new(
                    r.x + 28 + ((i - 1) % 3) as u16 * ((r.w - 56) / 3),
                    r.y + 144 + ((i - 1) / 3) as u16 * 114,
                    (r.w - 56) / 3 - 12,
                    100,
                );
                if rr.contains(x, y) {
                    self.open(APPS[i]);
                    break;
                }
            }
        }
    }
}
pub fn library_item_rect(r: Rect, list: bool, i: usize) -> Rect {
    let x = r.x + 198;
    let avail = r.w - 222;
    if list {
        Rect::new(x, r.y + 158 + i as u16 * 70, avail, 61)
    } else {
        let w = (avail - 14) / 2;
        Rect::new(
            x + (i % 2) as u16 * (w + 14),
            r.y + 158 + (i / 2) as u16 * 112,
            w,
            100,
        )
    }
}
pub fn parse_point(value: &str) -> Result<(u16, u16), &'static str> {
    let (x, y) = value.split_once(',').ok_or("point requires x,y")?;
    let x = x.parse::<u16>().map_err(|_| "invalid x")?;
    let y = y.parse::<u16>().map_err(|_| "invalid y")?;
    if x >= 1280 || y >= 720 {
        return Err("point out of 1280x720 bounds");
    }
    Ok((x, y))
}
pub fn parse_key(v: &str) -> Result<Event, &'static str> {
    if v == "alt+tab" {
        return Ok(Event::Cycle);
    }
    if v == "escape" {
        return Ok(Event::Escape);
    }
    if v == "super+w" {
        return Ok(Event::ToggleWindows);
    }
    if v == "super+a" {
        return Ok(Event::TogglePanel);
    }
    if let Some(n) = v.strip_prefix("super+kp") {
        let n = n.parse::<u8>().map_err(|_| "invalid position")?;
        return if (1..=9).contains(&n) {
            Ok(Event::Snap(n))
        } else {
            Err("position must be 1..9")
        };
    }
    let (n, move_window) = if let Some(n) = v.strip_prefix("super+shift+") {
        (n, true)
    } else {
        (v.strip_prefix("super+").ok_or("unknown shell key")?, false)
    };
    let n = n.parse::<u8>().map_err(|_| "invalid workspace")?;
    if (1..=9).contains(&n) {
        Ok(if move_window {
            Event::MoveFocused(n - 1)
        } else {
            Event::Workspace(n - 1)
        })
    } else {
        Err("workspace must be 1..9")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_changes_only_on_events() {
        let mut s = Shell::default();
        assert!(!s.dispatch(Event::Click(0, 500)));
        assert_eq!(s.changes, 0);
        assert!(s.dispatch(Event::Click(927, 150)));
        assert!(s.muted);
        s.dispatch(Event::Click(VOLUME.x + VOLUME.w - 1, 310));
        assert_eq!(s.volume, 150);
        assert!(s.muted);
        assert!(!s.dispatch(Event::Click(VOLUME.x + VOLUME.w - 1, 310)));
        s.dispatch(Event::Click(VOLUME.x, 310));
        assert_eq!(s.volume, 0);
    }
    #[test]
    fn windows_and_keypad() {
        let mut s = Shell::default();
        s.dispatch(parse_key("super+3").unwrap());
        assert_eq!(s.active, 2);
        assert!(s.window().is_none());
        let d = dock_rect(1);
        s.dispatch(Event::Click(d.x + 2, d.y + 2));
        assert_eq!(s.window().unwrap().app, App::Terminal);
        let r = s.rect();
        s.dispatch(Event::Click(r.x + 62, r.y + 20));
        assert!(s.window().unwrap().maximized);
        assert!(!s.panel);
        let r = s.rect();
        s.dispatch(Event::Click(r.x + 40, r.y + 20));
        assert!(s.window().is_none());
        assert!(s.app_open(App::Terminal));
        s.dispatch(Event::Click(d.x + 2, d.y + 2));
        assert!(s.window().unwrap().shown);
        s.dispatch(Event::Workspace(0));
        assert_eq!(s.window().unwrap().app, App::Library);
    }
    #[test]
    fn dock_targets_are_unique_and_surrounded_by_the_tray() {
        for i in 0..ultra_compositor_core::dock::SLOTS {
            let r=dock_rect(i);
            for x in r.x..r.x+r.w {
                assert_eq!(dock_at(x,r.y),Some(i));
                assert_eq!(dock_at(x,r.y+r.h-1),Some(i));
            }
        }
        assert_eq!(dock_at(755,665),None);
        assert_eq!(workspace_at(436,10),Some(0));
        assert_eq!(workspace_at(435,10),None);
    }
    #[test]
    fn reduced_effects_preserve_material_and_game_choice() {
        let mut s=Shell::default();
        for glass in [true,false] {
            s.glass=glass;
            for gaming in [true,false] {
                s.gaming=gaming;
                s.reduced=true;
                assert!(!s.effective_glass());
                s.reduced=false;
                assert_eq!(s.effective_glass(),glass && !gaming);
            }
        }
    }
    #[test]
    fn library_and_theme() {
        let mut s = Shell::default();
        let r = s.rect();
        s.dispatch(Event::Click(r.x + r.w - 50, r.y + 20));
        assert!(s.list);
        let item = library_item_rect(r, true, 2);
        s.dispatch(Event::Click(item.x + 2, item.y + 2));
        assert_eq!(s.section, 4);
        s.dispatch(Event::Click(1101, 150));
        assert!(s.gaming);
        assert!(!s.effective_glass());
        s.dispatch(Event::Click(1101, 150));
        assert!(s.effective_glass());
        s.dispatch(Event::Click(1100, 435));
        assert!(!s.glass);
        s.dispatch(Event::Click(accent_rect(2).x + 2, 500));
        assert_eq!(s.accent, 2);
    }
    #[test]
    fn exact_snap_and_restore_two_windows() {
        let mut s = Shell::default();
        assert_eq!(parse_key("super+kp4"), Ok(Event::Snap(4)));
        s.dispatch(Event::Snap(4));
        assert_eq!(s.rect(), Rect::new(0, 40, 640, 600));
        let d = dock_rect(1);
        s.dispatch(Event::Click(d.x + 2, d.y + 2));
        s.dispatch(Event::Snap(6));
        assert_eq!(s.visible().len(), 2);
        assert_eq!(s.rect(), Rect::new(640, 40, 640, 600));
        s.dispatch(Event::Snap(5));
        assert_eq!(s.rect(), Rect::new(0, 0, 1280, 720));
        assert_eq!(s.visible().len(), 1);
        s.dispatch(Event::Escape);
        assert_eq!(s.rect(), Rect::new(640, 40, 640, 600));
        assert_eq!(s.visible().len(), 2);
        for n in 1..=9 {
            let c = ultra_compositor_core::SnapPosition::new(n)
                .unwrap()
                .rect(ultra_compositor_core::Rect::new(0, 40, 1280, 600).unwrap())
                .unwrap();
            let r = Rect::new(
                c.x() as u16,
                c.y() as u16,
                c.width() as u16,
                c.height() as u16,
            );
            assert!(r.x + r.w <= 1280 && r.y + r.h <= 720 && r.w > 0 && r.h > 0);
        }
        s.dispatch(Event::MoveFocused(2));
        assert_eq!(s.visible().len(), 1);
        s.dispatch(Event::Workspace(2));
        assert_eq!(s.window().unwrap().app, App::Terminal);
    }
    #[test]
    fn adaptive_tab_stack() {
        let mut s = Shell::default();
        for i in [1, 3, 4, 5, 0] {
            let r = dock_rect(i);
            s.dispatch(Event::Click(r.x + 2, r.y + 2));
        }
        assert_eq!(s.shown_count(), 6);
        assert_eq!(s.visible().len(), 4);
        assert_eq!(s.stacked_count(), 2);
        let visible = s.visible();
        assert!(visible.iter().any(|w| w.app == s.window().unwrap().app));
        let current = s.window().unwrap().app;
        s.dispatch(Event::Cycle);
        assert_ne!(s.window().unwrap().app, current);
        assert!(s.visible().iter().any(|w| w.app == s.window().unwrap().app));
        assert_eq!(s.shown_count(), 6);
    }
    #[test]
    fn overview_recovers_grouped_and_minimized_without_losing_snap() {
        let mut s = Shell::default();
        for i in [1, 3, 4, 5, 0] {
            let r = dock_rect(i);
            s.dispatch(Event::Click(r.x + 2, r.y + 2));
        }
        assert_eq!(
            s.window_entries()
                .iter()
                .filter(|(_, status)| *status == WindowStatus::Grouped)
                .count(),
            2
        );
        let (i, (grouped, _)) = s
            .window_entries()
            .into_iter()
            .enumerate()
            .find(|(_, (_, status))| *status == WindowStatus::Grouped)
            .unwrap();
        s.dispatch(Event::Click(833, 20));
        assert!(s.window_menu);
        let r = window_row(i);
        s.dispatch(Event::Click(r.x + 20, r.y + 20));
        assert!(!s.window_menu);
        assert!(s.focused(grouped.app));
        assert!(s.visible().iter().any(|w| w.app == grouped.app));
        s.dispatch(Event::Snap(7));
        let r = s.rect();
        s.dispatch(Event::Click(r.x + 40, r.y + 20));
        assert!(!s.focused(grouped.app));
        let (i, (w, status)) = s
            .window_entries()
            .into_iter()
            .enumerate()
            .find(|(_, (w, _))| w.app == grouped.app)
            .unwrap();
        assert_eq!(status, WindowStatus::Minimized);
        assert_eq!(w.placement, Some(7));
        s.dispatch(parse_key("super+w").unwrap());
        let r = window_row(i);
        s.dispatch(Event::Click(r.x + 20, r.y + 20));
        assert!(s.focused(grouped.app));
        assert_eq!(s.window().unwrap().placement, Some(7));
        assert_eq!(s.shown_count(), 6);
    }
    #[test]
    fn overview_cancel_is_modal_and_workspace_local() {
        let mut s = Shell::default();
        let before = s.windows;
        s.dispatch(Event::ToggleWindows);
        s.dispatch(Event::Click(927, 490));
        assert!(!s.window_menu);
        assert_eq!(s.windows, before);
        s.dispatch(Event::ToggleWindows);
        s.dispatch(Event::Escape);
        assert!(!s.window_menu);
        assert!(s.panel);
        s.dispatch(Event::ToggleWindows);
        s.dispatch(Event::Workspace(1));
        assert!(!s.window_menu);
        assert!(s.window_entries().is_empty());
        s.dispatch(Event::Workspace(0));
        s.dispatch(Event::Snap(5));
        assert!(!s.dispatch(Event::ToggleWindows));
        assert!(!s.dispatch(Event::TogglePanel));
    }
    #[test]
    fn reject_bad_input() {
        assert!(parse_point("1280,0").is_err());
        assert!(parse_point("1,-2").is_err());
        assert!(parse_key("super+kp0").is_err());
        assert!(parse_key("super+kp10").is_err());
    }
}
