// SPDX-License-Identifier: GPL-2.0-only
// Test-only, existing paths preserved.
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fullscreen_dialogs_center_and_restore_focus(){
        let mut d=Desktop::default();let out=Rect::new(0,0,1920,1080).unwrap();
        d.map(1,ws(1)).unwrap();d.set_fullscreen(1,true).unwrap();
        d.map(2,ws(1)).unwrap();d.map(3,ws(1)).unwrap();
        d.set_parent(3,Some(1)).unwrap();
        let p=layout(&d,out).unwrap();
        assert_eq!(p.len(),2);assert_eq!(p[0].id,1);assert_eq!(p[0].rect,out);
        assert!(p[0].fullscreen&&!p[0].focused);assert_eq!(p[1].id,3);
        assert!(p[1].focused&&!p[1].fullscreen);
        assert_eq!(p[1].rect,Rect::new(480,220,960,640).unwrap());
        assert_eq!(d.focus(2),Err(Error::Inactive));
        assert!(!d.snap_focused(SnapPosition::new(5).unwrap()).unwrap());
        d.map(4,ws(1)).unwrap();d.set_parent(4,Some(3)).unwrap();
        assert_eq!(d.focused(),Some(4));assert_eq!(layout(&d,out).unwrap().len(),3);
        d.unmap(4).unwrap();assert_eq!(d.focused(),Some(3));
        d.minimize(3).unwrap();assert_eq!(d.focused(),Some(1));
        assert_eq!(layout(&d,out).unwrap().len(),1);
        d.focus(3).unwrap();assert_eq!(d.focused(),Some(3));
        d.unmap(3).unwrap();assert_eq!(d.focused(),Some(1));assert!(d.is_fullscreen());
    }
    #[test]
    fn maximized_dialog_keeps_parent_and_chrome_state(){
        let mut d=Desktop::default();let out=Rect::new(0,0,1920,1080).unwrap();
        d.map(1,ws(1)).unwrap();d.set_maximized(1,true).unwrap();
        d.map(2,ws(1)).unwrap();d.set_parent(2,Some(1)).unwrap();
        let p=layout(&d,out).unwrap();assert_eq!(p.len(),2);
        assert_eq!(d.maximized_root(),Some(1));assert!(!d.is_fullscreen());
        assert_eq!(p[0].id,1);assert_eq!(p[0].rect,out);assert!(!p[0].fullscreen);
        assert_eq!(p[1].id,2);assert!(p[1].focused);
        d.unmap(2).unwrap();assert_eq!(d.focused(),Some(1));assert_eq!(d.maximized_root(),Some(1));
        d.set_fullscreen(1,true).unwrap();d.map(3,ws(1)).unwrap();d.set_parent(3,Some(1)).unwrap();
        d.map(4,ws(1)).unwrap();assert!(d.fullscreen_family_member(3));assert!(!d.fullscreen_family_member(4));
        assert_eq!(d.fullscreen_root(),Some(1));
    }
    #[test]
    fn dialog_cycles_and_family_workspace_invariants(){
        let mut d=Desktop::default();
        for id in 1..=4 {d.map(id,ws(1)).unwrap();}
        d.map(5,ws(2)).unwrap();
        d.set_parent(2,Some(1)).unwrap();d.set_parent(3,Some(2)).unwrap();
        assert!(d.set_parent(1,Some(3)).is_err());
        assert!(d.set_parent(1,Some(1)).is_err());
        assert!(d.set_parent(4,Some(5)).is_err());
        d.set_fullscreen(1,true).unwrap();d.move_window(2,ws(2)).unwrap();
        assert!(!d.is_fullscreen());assert_eq!(d.active_window_count(),1);
        d.switch(ws(2));assert_eq!(d.active_window_count(),4);assert_eq!(d.parent(3),Some(2));
        d.unmap(2).unwrap();assert_eq!(d.parent(3),Some(1));
    }
    fn ws(n: u8) -> Workspace {
        Workspace::new(n).unwrap()
    }
    fn layout(d: &Desktop, rect: Rect) -> Result<LayoutBuffer, Error> {
        let mut out = LayoutBuffer::default();
        d.layout_into(rect, &mut out)?;
        Ok(out)
    }
    fn output() -> Rect {
        Rect::new(0, 0, 1920, 1080).unwrap()
    }
    #[test]
    fn maximize_is_not_fullscreen_and_restores_layout(){
        let mut d=Desktop::default();
        let area=Rect::new(30,54,1220,568).unwrap();
        d.map(1,d.active()).unwrap();d.map(2,d.active()).unwrap();
        let mut b=LayoutBuffer::default();
        d.set_maximized(2,true).unwrap();d.layout_into(area,&mut b).unwrap();
        assert_eq!(b.len(),1);assert_eq!(b.iter().next().unwrap().rect,area);
        assert!(!d.is_fullscreen());assert!(!b.iter().next().unwrap().fullscreen);
        d.set_maximized(2,false).unwrap();d.layout_into(area,&mut b).unwrap();
        assert_eq!(b.len(),2);
    }
    #[test]
    fn nine_workspaces() {
        for i in 1..=9 {
            assert_eq!(ws(i).number(), i);
        }
        assert_eq!(Workspace::new(0), Err(Error::InvalidWorkspace));
        assert_eq!(Workspace::new(10), Err(Error::InvalidWorkspace));
    }
    #[test]
    fn map_rejects_invalid_duplicate_and_capacity() {
        let mut d = Desktop::default();
        assert_eq!(d.map(0, ws(1)), Err(Error::InvalidId));
        d.map(1, ws(1)).unwrap();
        assert_eq!(d.map(1, ws(2)), Err(Error::Duplicate));
        for id in 2..=MAX_WINDOWS as u64 {
            d.map(id, ws(1)).unwrap();
        }
        assert_eq!(d.map(999, ws(2)), Err(Error::Capacity));
    }
    #[test]
    fn hidden_workspace_does_not_render() {
        let mut d = Desktop::default();
        d.map(1, ws(2)).unwrap();
        assert!(!d.pending_frame());
        assert!(layout(&d, output()).unwrap().is_empty());
        d.switch(ws(2));
        assert_eq!(d.focused(), Some(1));
        assert!(d.take_frame().is_some());
    }
    #[test]
    fn frame_gate_coalesces_and_idle_sleeps() {
        let mut d = Desktop::default();
        assert_eq!(d.take_frame(), None);
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        assert_eq!(d.take_frame(), Some(1));
        assert_eq!(d.take_frame(), None);
        d.focus(2).unwrap();
        assert_eq!(d.take_frame(), None);
        d.focus(1).unwrap();
        assert_eq!(d.take_frame(), Some(2));
    }
    #[test]
    fn tiled_geometry_is_bounded_and_disjoint() {
        let mut d = Desktop::default();
        for id in 1..=6 {
            d.map(id, ws(1)).unwrap();
        }
        let r = layout(&d, output()).unwrap();
        assert_eq!(r.len(), 6);
        for (i, a) in r.iter().enumerate() {
            assert!(output().contains(a.rect));
            for b in r.iter().skip(i + 1) {
                assert!(!a.rect.overlaps(b.rect));
            }
        }
    }
    #[test]
    fn too_small_output_fails_without_panic() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        assert_eq!(
            layout(&d, Rect::new(0, 0, 2, 2).unwrap()),
            Err(Error::Geometry)
        );
        assert_eq!(Rect::new(u32::MAX, 0, 2, 2), Err(Error::Geometry));
    }
    #[test]
    fn crowded_auto_focus_and_snap_conflicts() {
        let mut d = Desktop::default();
        let ws = Workspace::new(1).unwrap();
        let a = Rect::new(0, 0, 1280, 720).unwrap();
        for id in 1..=9 {
            d.map(id, ws).unwrap();
        }
        assert_eq!(d.active_window_count(), 9);
        let out = layout(&d, a).unwrap();
        assert_eq!(out.len(), 4);
        assert!(out.iter().any(|p| p.id == 9 && p.focused));
        d.focus(1).unwrap();
        assert!(layout(&d, a).unwrap().iter().any(|p| p.id == 9));
        d.focus(8).unwrap();
        assert!(layout(&d, a)
            .unwrap()
            .iter()
            .any(|p| p.id == 8 && p.focused));
        d.snap_focused(SnapPosition::new(4).unwrap()).unwrap();
        d.focus(9).unwrap();
        d.snap_focused(SnapPosition::new(6).unwrap()).unwrap();
        let out = layout(&d, a).unwrap();
        assert_eq!(out.len(), 2);
        assert!(!out[0].rect.overlaps(out[1].rect));
        d.focus(7).unwrap();
        let out = layout(&d, a).unwrap();
        assert!(out.iter().any(|p| p.id == 7 && p.focused));
        assert_eq!(d.active_window_count(), 9);
    }
    #[test]
    fn keypad_snap_exact_and_resize_safe() {
        let mut d = Desktop::default();
        d.map(1, Workspace::new(1).unwrap()).unwrap();
        let area = Rect::new(10, 20, 1281, 721).unwrap();
        assert!(d.snap_focused(SnapPosition::new(4).unwrap()).unwrap());
        assert!(!d.snap_focused(SnapPosition::new(4).unwrap()).unwrap());
        d.map(2, Workspace::new(1).unwrap()).unwrap();
        d.snap_focused(SnapPosition::new(6).unwrap()).unwrap();
        let a = layout(&d, area).unwrap();
        assert_eq!(a[0].rect, Rect::new(10, 20, 640, 721).unwrap());
        assert_eq!(a[1].rect, Rect::new(650, 20, 641, 721).unwrap());
        assert!(!a[0].rect.overlaps(a[1].rect));
        d.snap_focused(SnapPosition::new(5).unwrap()).unwrap();
        assert_eq!(layout(&d, area).unwrap()[0].rect, area);
        assert!(d.is_fullscreen());
        d.toggle_fullscreen(2).unwrap();
        assert_eq!(layout(&d, area).unwrap().as_slice(), a.as_slice());
        for n in 1..=9 {
            assert!(area.contains(SnapPosition::new(n).unwrap().rect(area).unwrap()));
        }
        assert!(SnapPosition::new(0).is_err());
        assert!(SnapPosition::new(1)
            .unwrap()
            .rect(Rect::new(0, 0, 1, 1).unwrap())
            .is_err());
    }
    #[test]
    fn fullscreen_only_visible_and_per_workspace() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        d.toggle_fullscreen(1).unwrap();
        assert_eq!(
            layout(&d, output()).unwrap().as_slice(),
            &[Placement {
                id: 1,
                rect: output(),
                focused: true,
                fullscreen: true
            }]
        );
        assert_eq!(d.focus(2), Err(Error::Inactive));
        d.switch(ws(2));
        assert!(layout(&d, output()).unwrap().is_empty());
        d.switch(ws(1));
        d.toggle_fullscreen(1).unwrap();
        assert_eq!(layout(&d, output()).unwrap().len(), 2);
    }
    #[test]
    fn move_and_unmap_restore_focus() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        d.toggle_fullscreen(2).unwrap();
        d.move_window(2, ws(3)).unwrap();
        assert_eq!(d.focused(), Some(1));
        d.switch(ws(3));
        assert_eq!(d.focused(), Some(2));
        assert!(!layout(&d, output()).unwrap()[0].fullscreen);
        d.unmap(2).unwrap();
        assert!(d.focused().is_none());
    }
    #[test]
    fn floating_clips_to_output() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.set_mode(1, Mode::Floating(Rect::new(1900, 1000, 400, 500).unwrap()))
            .unwrap();
        assert!(output().contains(layout(&d, output()).unwrap()[0].rect));
    }
    #[test]
    fn focus_cycle_wraps() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        assert_eq!(d.cycle(false), Some(1));
        assert_eq!(d.cycle(true), Some(2));
    }
    #[test]
    fn layout_recovers_after_capacity_and_geometry_errors() {
        let mut d = Desktop::default();
        for id in 1..=MAX_WINDOWS as u64 {
            d.map(id, ws(1)).unwrap();
        }
        let mut buffer = LayoutBuffer::default();
        d.layout_into(output(), &mut buffer).unwrap();
        assert!(buffer.len() < MAX_WINDOWS);
        assert!(buffer
            .iter()
            .any(|p| p.id == MAX_WINDOWS as u64 && p.focused));
        assert_eq!(d.active_window_count(), MAX_WINDOWS);
        assert_eq!(
            d.layout_into(Rect::new(0, 0, 2, 2).unwrap(), &mut buffer),
            Err(Error::Geometry)
        );
        assert!(buffer.is_empty());
        for id in 1..=MAX_WINDOWS as u64 - 2 {
            d.unmap(id).unwrap();
        }
        d.layout_into(output(), &mut buffer).unwrap();
        assert_eq!(buffer.len(), 2);
        assert_eq!(buffer[0].id, 255);
        assert_eq!(buffer[1].id, 256);
        assert!(d.map(999, ws(2)).is_ok());
    }
    #[test]
    fn dense_remove_keeps_order_and_reuses_slot() {
        let mut d = Desktop::default();
        let mut buffer = LayoutBuffer::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        d.map(3, ws(1)).unwrap();
        d.unmap(2).unwrap();
        d.map(4, ws(1)).unwrap();
        d.layout_into(output(), &mut buffer).unwrap();
        assert_eq!([buffer[0].id, buffer[1].id, buffer[2].id], [1, 3, 4]);
        d.focus(1).unwrap();
        assert_eq!(d.cycle(true), Some(4));
    }
    #[cfg(feature = "alloc")]
    #[test]
    fn alloc_compatibility_matches_fixed_layout() {
        let mut d = Desktop::default();
        let mut buffer = LayoutBuffer::default();
        d.map(10, ws(1)).unwrap();
        d.map(20, ws(1)).unwrap();
        d.set_mode(20, Mode::Floating(Rect::new(10, 20, 80, 90).unwrap()))
            .unwrap();
        d.layout_into(output(), &mut buffer).unwrap();
        assert_eq!(
            d.placements(output()).unwrap().as_slice(),
            buffer.as_slice()
        );
    }
}

#[cfg(test)]
mod daily_windows_tests {
    use super::*;
    #[test]
    fn minimize_retains_and_cycle_restores_client() {
        let mut d=Desktop::default();
        let ws=d.active();
        d.map(1,ws).unwrap(); d.map(2,ws).unwrap();
        d.set_fullscreen(2,true).unwrap();
        d.minimize(2).unwrap();
        assert_eq!(d.focused(),Some(1)); assert!(!d.is_fullscreen()); assert_eq!(d.len(),2);
        let area=Rect::new(0,0,1280,720).unwrap();
        let mut layout=LayoutBuffer::default();
        d.layout_into(area,&mut layout).unwrap();
        assert_eq!(layout.len(),1);
        assert_eq!(d.cycle(false),Some(2));
        d.layout_into(area,&mut layout).unwrap();
        assert_eq!(layout.len(),2);
        d.set_fullscreen(2,true).unwrap();d.set_fullscreen(2,true).unwrap();
        assert!(d.is_fullscreen());d.set_fullscreen(2,false).unwrap();assert!(!d.is_fullscreen());
    }
}
