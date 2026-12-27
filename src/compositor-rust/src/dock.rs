// SPDX-License-Identifier: GPL-2.0-only
//! A taskbar is a view of real managed windows, never a synthetic preview.
pub const GAMES: usize = 7;
pub const SLOTS: usize = GAMES + 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DockStatus {
    pub count: u8,
    pub minimized: u8,
    pub focused: bool,
}
impl DockStatus {
    pub fn include(&mut self, minimized:bool,focused:bool) {
        self.count=self.count.saturating_add(1);
        if minimized { self.minimized=self.minimized.saturating_add(1); }
        self.focused|=focused;
    }
}

/// Only known application identifiers, falling back to exact titles for
/// ULTRA's own GTK utilities; never interpret app metadata as commands.
pub fn identify(app_id:&str,title:&str)->Option<usize>{
    if ["Alacritty","alacritty","org.alacritty.Alacritty"].iter().any(|id|app_id.eq_ignore_ascii_case(id)){return Some(1);}
    if ["brave","brave-browser","com.brave.Browser","brave-browser-beta"].iter().any(|id|app_id.eq_ignore_ascii_case(id)){return Some(3);}
    if ["ultra-archivos","org.ultra.Archivos","org.ultra.archivos"].iter().any(|id|app_id.eq_ignore_ascii_case(id)){return Some(2);}
    match app_id {
        "grafito-launcher"=>return Some(0),
        "grafito-terminal"=>return Some(1),
        "grafito-browser-unavailable"=>return Some(3),
        "grafito-editor"=>return Some(4),
        "grafito-monitor"=>return Some(5),
        "grafito-settings"=>return Some(6),
        "grafito-games"=>return Some(GAMES),
        _=>{}
    }
    match title {
        "Grafito / Aplicaciones"=>Some(0),
        "Grafito / Terminal"=>Some(1),
        "ULTRA Archivos"|"ULTRA / Archivos"|"ULTRA / Biblioteca"|"ULTRA Archivos / Biblioteca"|"ULTRA ARCHIVOS"|"ULTRA / ARCHIVOS"=>Some(2),
        "Grafito / Navegador"=>Some(3),
        "GRAFITO • Editor Wayland"=>Some(4),
        "Grafito / Equipo"=>Some(5),
        "Grafito / Configuración"=>Some(6),
        "Grafito / Juegos"=>Some(GAMES),
        _=>None,
    }
}
pub fn launch_flag(index:usize)->u16{
    // Games uses the existing typed extra action, outside the launch bitset.
    [64,4,2,16,1,32,8].get(index).copied().unwrap_or(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_view_tracks_other_workspaces_and_minimized_clients(){
        let mut d=crate::Desktop::default();
        let a=d.active();let b=crate::Workspace::new(2).unwrap();
        d.map(11,a).unwrap();d.map(12,b).unwrap();
        assert_eq!(d.dock_window(11).map(|(w,m,_)|(w,m)),Some((a,false)));
        d.minimize(12).unwrap();
        assert_eq!(d.dock_window(12).map(|(w,m,_)|(w,m)),Some((b,true)));
        d.switch(b);d.focus(12).unwrap();
        assert_eq!(d.dock_window(12).map(|(w,m,_)|(w,m)),Some((b,false)));
        assert_eq!(d.focused(),Some(12));
        assert_eq!(d.dock_window(99),None);
    }
    #[test]
    fn games_is_a_launcher_not_a_guess_at_a_game_title(){
        assert_eq!(identify("grafito-games",""),Some(GAMES));
        assert_eq!(identify("","Grafito / Juegos"),Some(GAMES));
        assert_eq!(identify("","Steam"),None);
        assert_eq!(identify("","ULTRA / Juegos en vivo"),None);
        assert_eq!(launch_flag(GAMES),0);
        assert!(SLOTS<=u8::BITS as usize);
    }
    #[test]
    fn bounded_identity_and_status(){
        assert_eq!(identify("brave-browser","Sensitive page"),Some(3));
        assert_eq!(identify("org.alacritty.Alacritty","shell"),Some(1));
        assert_eq!(identify("","Grafito / Configuración"),Some(6));
        assert_eq!(identify("","not Brave"),None);
        assert_eq!(identify("not-brave","Private page - Brave"),None);
        let mut s=DockStatus::default();
        s.include(true,false);s.include(false,true);assert_eq!(s,DockStatus{count:2,minimized:1,focused:true});
        assert_eq!(launch_flag(4),1);assert_eq!(launch_flag(7),0);
    }
}
