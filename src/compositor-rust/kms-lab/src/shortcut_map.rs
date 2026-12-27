// SPDX-License-Identifier: GPL-2.0-only
//! Fixed global evdev shortcuts for the native Grafito session.
//! Window shortcuts are delegated to the portable compositor controls.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Action { Launch(u16), Extra(u8), Screenshot, ScreenshotWindow, ToggleEffects, Exit }

/// Exact modifier mask; extra modifiers must not accidentally launch an app.
pub const SUPER:u8=1;
pub const SHIFT:u8=2;
pub const ALT:u8=4;
pub const CTRL:u8=8;
pub const EXTRA_FIRST:u8=0x50;
pub const EXTRA_LAST:u8=0x68;
pub fn extra_bit(code:u8)->u32{
    if (EXTRA_FIRST..=EXTRA_LAST).contains(&code){1<<(code-EXTRA_FIRST)}else{0}
}
pub fn lookup(code:u16,mods:u8)->Option<Action>{
    use Action::*;
    // Media keys are independent of ordinary modifiers, as in Hyprland.
    let media=match code{113=>2048,114=>1024,115=>512,_=>0};
    if media!=0{return Some(Launch(media));}
    let action=match (mods,code){
        (0,99|210)|(SUPER,31)=>Screenshot,
        (ALT,99|210)|(SUPER,99|210)=>ScreenshotWindow,
        (m,30) if m==SUPER|SHIFT=>ToggleEffects,
        (3,50)=>Exit,                               // Super+Shift+M: console
        (SUPER,49)=>Launch(1),                      // editor
        (SUPER,18)=>Launch(2),                      // files
        (SUPER,28)|(12,20)=>Launch(4),              // terminal
        (SUPER,23)|(SUPER,25)|(SUPER,50)|(9,50)|(3,25)=>Launch(8), // settings
        (SUPER,48)=>Launch(16),                     // Brave
        (SUPER,67)=>Launch(32),                    // native telemetry
        (SUPER,1)|(10,1)=>Extra(0x67),              // actual task manager
        (SUPER,19)|(SUPER,57)|(ALT,60)|(9,19)|(3,57)=>Launch(64), // launch/search
        (SUPER,35)|(SUPER,59)=>Launch(128),        // help
        (SUPER,15)=>Launch(256),                   // workspaces
        (SUPER,52)=>Launch(4096),                  // emoji
        (3,32)=>Extra(0x50),                       // Discord
        (SUPER,33)=>Extra(0x52),                  // search files
        (5,18)=>Extra(0x53),                      // classic files
        (9,18)=>Extra(0x54),                      // BMO project explorer
        (SUPER,65)=>Extra(0x55),                  // F7 storage
        (SUPER,22)=>Extra(0x56),                  // USB
        (3,33)=>Extra(0x57),                      // personal files
        (SUPER,34)=>Extra(0x58),                  // Brave GPU
        (SUPER,47)|(3,47)=>Extra(0x59),            // clipboard history
        (SUPER,66)=>Extra(0x5a),                  // F8 energy
        (SUPER,68)=>Extra(0x5b),                  // F10 live games
        (3,34)=>Extra(0x5c),                      // graphics diagnostics
        (SUPER,30)|(9,30)=>Extra(0x5d),           // sound/equalizer
        (5,30)=>Extra(0x5e),                      // per-app audio mixer
        (SUPER,46)=>Extra(0x5f),                  // dismiss notifications
        (3,49)=>Extra(0x60),                      // restore notification
        (3,23)=>Extra(0x61),                      // incident log
        (SUPER,87)=>Extra(0x62),                 // Hyprland diagnostic start; Super+Alt+F11 fullscreen
        (3,87)=>Extra(0x63),                     // diagnostics marker
        (9,87)=>Extra(0x64),                     // diagnostics panel
        (SUPER,36)=>Extra(0x65),                 // native games launcher
        (3,19)=>Extra(0x66),                     // recent apps
        (3,18)=>Extra(0x68),                     // Windows files
        _=>return None,
    };
    Some(action)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn global_chords_are_exact_and_do_not_capture_window_actions(){
        assert_eq!(lookup(47,SUPER),Some(Action::Extra(0x59)));
        assert_eq!(lookup(47,SUPER|SHIFT),Some(Action::Extra(0x59)));
        for key in [46,47] { // C, V: ordinary application clipboard stays local
            assert_eq!(lookup(key,CTRL),None);
            assert_eq!(lookup(key,CTRL|SHIFT),None);
        }
        assert_eq!(lookup(49,SUPER),Some(Action::Launch(1)));
        assert_eq!(lookup(47,SUPER|CTRL),None); // float/tile
        assert_eq!(lookup(79,SUPER),None); // numpad snap
        assert_eq!(lookup(10,SUPER|SHIFT),None); // workspace move
        assert_eq!(lookup(10,SUPER),None);
        assert_eq!(lookup(16,SUPER),None); // close
        assert_eq!(lookup(15,ALT|SHIFT),None); // previous window
        assert_eq!(lookup(62,ALT),None); // close
        assert_eq!(lookup(18,SUPER|CTRL),Some(Action::Extra(0x54)));
        assert_eq!(lookup(18,SUPER|ALT|CTRL),None);
        assert_eq!(lookup(50,SUPER|SHIFT|ALT),None);
        assert_eq!(lookup(87,SUPER),Some(Action::Extra(0x62)));
        assert_eq!(lookup(87,SUPER|ALT),None); // native fullscreen via core
        assert_eq!(lookup(32,SUPER|SHIFT),Some(Action::Extra(0x50)));
        assert_eq!(lookup(36,SUPER),Some(Action::Extra(0x65)));
        assert_eq!(lookup(99,0),Some(Action::Screenshot));
        assert_eq!(lookup(31,SUPER),Some(Action::Screenshot));
        assert_eq!(lookup(31,SUPER|SHIFT),None);
        assert_eq!(lookup(99,ALT),Some(Action::ScreenshotWindow));
        assert_eq!(lookup(99,SUPER),Some(Action::ScreenshotWindow));
        assert_eq!(lookup(99,CTRL),None);
        assert_eq!(lookup(30,SUPER|SHIFT),Some(Action::ToggleEffects));
        assert_eq!(lookup(30,SUPER|SHIFT|ALT),None);
        assert_eq!(lookup(30,SUPER),Some(Action::Extra(0x5d)));
        assert_eq!(lookup(30,CTRL),None);
        assert_eq!(lookup(20,CTRL|ALT),Some(Action::Launch(4)));
        assert_eq!(lookup(1,CTRL|SHIFT),Some(Action::Extra(0x67)));
        for code in EXTRA_FIRST..=EXTRA_LAST{assert_eq!(extra_bit(code).count_ones(),1);}
        assert_eq!(extra_bit(0x42),0);
    }
}
