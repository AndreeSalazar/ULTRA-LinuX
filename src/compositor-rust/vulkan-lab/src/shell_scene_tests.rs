// SPDX-License-Identifier: GPL-2.0-only
// Test-only, existing paths preserved.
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
    fn live_dock_draws_all_real_entries_within_budget(){
        let mut st=Shell::empty();st.prisma=true;st.panel=false;
        for minimized in [0,12] {
            let mut status=u::RealStatus::default();
            for item in &mut status.dock { item.count=12;item.minimized=minimized; }
            st.real_status=Some(status);
            let mut scene=build_shell(&st,None,"19:31");
            for scale in [1.,1.5,2.] {
                scene.set_raster_scale(scale);
                for i in 0..ultra_compositor_core::dock::SLOTS {
                    let r=u::dock_rect(i);st.pointer=Some((r.x+20,r.y+20));
                    assert_eq!(st.hovered(),Some(i));
                    render_shell_into(&mut scene,&st,None,None,"19:31");
                    assert!(scene.vertices.len()<300_000);
                    assert!(scene.dock_range.1<20_000,"dock={} slot={i} scale={scale}",scene.dock_range.1);
                }
            }
        }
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
    fn satin_dock_respects_matte_reduced_and_budget(){
        let mut state=Shell::empty();state.prisma=true;state.panel=false;state.glass=true;
        let satin=build_shell(&state,None,"19:31");
        state.glass=false;
        let matte=build_shell(&state,None,"19:31");
        assert!(satin.dock_range.1>matte.dock_range.1);
        assert!(satin.dock_range.1<20_000);
        state.glass=true;state.reduced=true;
        let reduced=build_shell(&state,None,"19:31");
        assert_eq!(reduced.dock_range.1,matte.dock_range.1);
        for i in 0..7{
            let r=u::dock_rect(i);state.dispatch(u::Event::Move(r.x+r.w/2,r.y+r.h/2));
            assert_eq!(state.hovered(),Some(i));
        }
    }
    #[test]
    fn native_frame_satin_does_not_paint_client_body(){
        use ultra_compositor_core::{Rect as Physical,decoration::Frame};
        for (w,h) in [(1280,720),(1920,1080),(3840,2160)] {
            let frame=Frame::new(Physical::new(42,82,800,480).unwrap()).unwrap();
            let mut scene=Scene::new(true);
            let (_,len)=scene.append_window_frame(frame,true,false,"Grafito / Ventana de prueba",w,h);
            assert!(len>0&&len<10_000);
            for v in &scene.vertices {
                let x=(v.pos[0]+1.)*w as f32/2.;
                let y=(v.pos[1]+1.)*h as f32/2.;
                let body=frame.body;
                // Strictly interior, avoiding shared antialiased boundary.
                assert!(!(x>body.x() as f32+1.&&x<(body.x()+body.width()) as f32-1.
                       &&y>body.y() as f32+1.&&y<(body.y()+body.height()) as f32-1.));
                assert!(v.pos.iter().all(|x|x.is_finite()));
            }
            assert_eq!(frame.buttons.len(),3);
        }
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
