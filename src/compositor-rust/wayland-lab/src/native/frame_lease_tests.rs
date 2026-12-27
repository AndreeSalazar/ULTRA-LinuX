// SPDX-License-Identifier: GPL-2.0-only
//! Isolated real Wayland protocol regression fixtures.
use super::*;
use smithay::wayland::compositor::SurfaceAttributes;
use std::{os::unix::fs::DirBuilderExt,process::{Child,Command,Stdio}};
use ultra_compositor_core::frame_transaction::Output as TransactionOutput;
struct Fixture{path:std::path::PathBuf,child:Option<Child>}
impl Drop for Fixture{
    fn drop(&mut self){
        if let Some(c)=self.child.as_mut(){let _=c.kill();let _=c.wait();}
        let _=std::fs::remove_dir_all(&self.path);
    }
}
fn until(server:&mut NativeSession,fixture:&mut Fixture,marker:&str,pending:bool)->Result<()>{
    let deadline=Instant::now()+Duration::from_secs(8);
    while !fixture.path.join(marker).exists(){
        if pending{server.dispatch_pending_frame()?;}else{server.pump()?;}
        if fixture.child.as_mut().unwrap().try_wait()?.is_some(){
            return Err(format!("client exited: {}",std::fs::read_to_string(fixture.path.join("client.log")).unwrap_or_default()).into());
        }
        if Instant::now()>=deadline{return Err(format!("timeout waiting for {marker}").into());}
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}
#[test]
#[ignore="requires isolated real Python Wayland wire client"]
fn real_buffer_lease_and_callback_generation()->Result<()>{
    let path=std::env::temp_dir().join(format!("grafito-frame-lease-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    std::fs::DirBuilder::new().mode(0o700).create(&path)?;
    let mut fixture=Fixture{path:path.clone(),child:None};
    let mut server=NativeSession::new(&path)?;
    server.switch(0);
    let log=std::fs::File::create(path.join("client.log"))?;
    let client_dir=std::env::var_os("GRAFITO_TEST_CLIENT_DIR").map(std::path::PathBuf::from).unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf());
    fixture.child=Some(Command::new("/usr/bin/python3").arg(client_dir.join("probe.py"))
        .args(["cc2200","lease-done","lease"]).current_dir(&path)
        .env("XDG_RUNTIME_DIR",&path).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
        .stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log)).spawn()?);
    until(&mut server,&mut fixture,"lease-first",false)?;
    let deadline=Instant::now()+Duration::from_secs(4);
    while server.surfaces!=1{server.pump()?;assert!(Instant::now()<deadline,"first surface: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
    let root=server.state.space.elements().find_map(window_surface).ok_or("mapped root")?;
    let old=with_renderer_surface_state(&root,|s|s.buffer().cloned()).flatten().ok_or("no first real buffer")?;
    let mut tx=TransactionOutput::new();
    let first=tx.begin(1).map_err(|_|"begin")?;
    server.admit_frame(first)?;
    // SHM is normally copied, so only DMA requires this lease in production.
    // Pin this real protocol Buffer through the SAME batch ownership
    // storage to exercise release semantics without physical DMA hardware.
    server.cohorts.pending_frame.as_mut().unwrap().buffers.push(old);
    assert_eq!(server.cohorts.pending_frame.as_ref().unwrap().callback_count,1);
    assert!(server.admit_frame(first).is_err());
    assert!(server.presented().is_err());
    assert!(server.pump().is_err());
    let mut wrong=TransactionOutput::new();
    // Different serial, same output model: must not retire first.
    wrong.next_epoch().map_err(|_|"epoch")?;
    assert!(server.complete_frame(wrong.begin(1).map_err(|_|"wrong")?).is_err());
    let generation=server.generation;
    std::fs::write(path.join("lease-replace"),b"")?;
    until(&mut server,&mut fixture,"lease-committed",true)?;
    assert_eq!(server.generation,generation,"protocol dispatcher must not rebuild scene");
    assert_eq!(server.cohorts.pending_frame.as_ref().unwrap().callback_count,1);
    let later=with_states(&root,|s|s.cached_state.get::<SurfaceAttributes>().current().frame_callbacks.len());
    assert_eq!(later,1,"second commit callback stays outside first snapshot");
    tx.gpu_ready(first).map_err(|_|"ready")?;tx.queue(first).map_err(|_|"queue")?;
    tx.presented(first,1).map_err(|_|"flip")?;
    server.complete_frame(first)?;
    assert!(server.complete_frame(first).is_err());
    // Read first callback and wl_buffer.release on the wire BEFORE allowing
    // the second transaction. No server-side simulated callback result.
    let deadline=Instant::now()+Duration::from_secs(8);
    while !path.join("lease-first-done").exists(){
        assert!(Instant::now()<deadline,"first callback/release: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!path.join("lease-done").exists());
    server.pump()?;
    let second=tx.begin(0).map_err(|_|"second begin")?;server.admit_frame(second)?;
    assert_eq!(server.cohorts.pending_frame.as_ref().unwrap().callback_count,1);
    tx.gpu_ready(second).map_err(|_|"ready")?;tx.queue(second).map_err(|_|"queue")?;
    tx.presented(second,0).map_err(|_|"flip")?;server.complete_frame(second)?;
    let deadline=Instant::now()+Duration::from_secs(8);
    while !path.join("lease-second-done").exists(){assert!(Instant::now()<deadline,"second callback: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
    std::fs::write(path.join("lease-third"),b"")?;
    until(&mut server,&mut fixture,"lease-third-committed",false)?;
    server.pump()?;
    let third=tx.begin(1).map_err(|_|"third begin")?;server.admit_frame(third)?;
    assert_eq!(server.cohorts.pending_frame.as_ref().unwrap().callback_count,1);
    std::fs::write(path.join("lease-destroy"),b"")?;
    until(&mut server,&mut fixture,"lease-destroyed",true)?;
    assert!(!root.is_alive(),"actual surface destruction not dispatched");
    tx.gpu_ready(third).map_err(|_|"ready")?;tx.queue(third).map_err(|_|"queue")?;
    tx.presented(third,1).map_err(|_|"flip")?;server.complete_frame(third)?;
    let deadline=Instant::now()+Duration::from_secs(8);
    while !path.join("lease-done").exists(){assert!(Instant::now()<deadline,"destroyed callback cleanup: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
    let stats=server.frame_lease_stats();
    assert_eq!((stats.admitted,stats.retired,stats.callbacks),(3,3,2));
    assert!(stats.dispatched_pending>0);
    println!("GRAFITO_REAL_FRAME_LEASE_PASS old_buffer_held_until_confirmation=true callbacks_generation_exact=true stale_rejected=true destroyed_callback_cancelled=true pending_dispatches={} actual_wire=true scope=shm_lease_fixture",stats.dispatched_pending);
    Ok(())
}
#[test]
#[ignore="requires isolated real Python Wayland wire client"]
fn real_mailbox_cohorts_discard_and_retry()->Result<()>{mailbox_fixture(false)}
#[test]
#[ignore="requires isolated real Python Wayland wire client"]
fn real_mailbox_supersede_keeps_callback_order()->Result<()>{mailbox_fixture(true)}
fn mailbox_fixture(supersede:bool)->Result<()>{
    use ultra_compositor_core::frame_mailbox::Mailbox;
    let path=std::env::temp_dir().join(format!("grafito-mailbox-lease-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    std::fs::DirBuilder::new().mode(0o700).create(&path)?;
    let mut fixture=Fixture{path:path.clone(),child:None};
    let mut server=NativeSession::new(&path)?;
    server.switch(0);
    let log=std::fs::File::create(path.join("client.log"))?;
    let client_dir=std::env::var_os("GRAFITO_TEST_CLIENT_DIR").map(std::path::PathBuf::from).unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf());
    fixture.child=Some(Command::new("/usr/bin/python3").arg(client_dir.join("probe.py"))
        .args(["cc2200","lease-done",if supersede{"supersede"}else{"mailbox"}]).current_dir(&path)
        .env("XDG_RUNTIME_DIR",&path).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
        .stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log)).spawn()?);
    until(&mut server,&mut fixture,"lease-first",false)?;
    let deadline=Instant::now()+Duration::from_secs(4);
    while server.surfaces!=1{server.pump()?;assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));}
    let root=server.state.space.elements().find_map(window_surface).ok_or("mapped root")?;
    let old=with_renderer_surface_state(&root,|s|s.buffer().cloned()).flatten().ok_or("no first buffer")?;
    let mut m=Mailbox::new(7).unwrap();
    let a=m.begin().unwrap();server.admit_mailbox_frame(a)?;
    let i=server.mailbox_index(a)?;server.cohorts.mailbox_frames[i].as_mut().unwrap().buffers.push(old);
    assert_eq!(server.cohorts.mailbox_frames[i].as_ref().unwrap().callback_count,1);
    assert!(server.discard_mailbox_frame(a).is_err());
    assert!(server.mailbox_preflight_submit(a).is_err());
    assert!(server.complete_mailbox_frame(a).is_err());
    assert!(server.pump_mailbox().is_err());
    m.producer_ready(a).unwrap();server.mailbox_gpu_ready(a)?;
    if !supersede{m.submit(a).unwrap();server.mailbox_submitted(a)?;}
    std::fs::write(path.join("lease-replace"),b"")?;
    until(&mut server,&mut fixture,"lease-committed",true)?;
    assert_eq!(server.cohorts.mailbox_frames[i].as_ref().unwrap().callback_count,1);
    assert!(server.pump().is_err());
    server.pump_mailbox()?;
    let b=m.begin().unwrap();server.admit_mailbox_frame(b)?;
    let j=server.mailbox_index(b)?;
    assert_eq!(server.cohorts.mailbox_frames[j].as_ref().unwrap().callback_count,1);
    assert!(server.admit_mailbox_frame(b).is_err());
    assert!(server.pump_mailbox().is_err());
    assert!(server.discard_mailbox_frame(b).is_err());
    m.producer_ready(b).unwrap();server.mailbox_gpu_ready(b)?;
    if supersede{
        assert!(server.mailbox_preflight_submit(a).is_err());
        server.mailbox_preflight_submit(b)?;
        assert_eq!(m.discard_obsolete(),Some(a));server.discard_mailbox_frame(a)?;
        assert_eq!(server.cohorts.mailbox_frames[j].as_ref().unwrap().callback_count,2);
        assert_eq!(server.frame_lease_stats().callbacks,0);
        assert!(server.complete_mailbox_frame(a).is_err());
        m.submit(b).unwrap();server.mailbox_submitted(b)?;
        m.presented(b,b.slot()).unwrap();server.complete_mailbox_frame(b)?;
        let deadline=Instant::now()+Duration::from_secs(8);
        while !path.join("lease-done").exists(){assert!(Instant::now()<deadline,"supersede: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
        let st=server.frame_lease_stats();
        assert_eq!((st.admitted,st.retired,st.discarded,st.requeued,st.callbacks),(2,1,1,1,2));
        assert!(!server.any_frame());
        println!("GRAFITO_REAL_MAILBOX_SUPERSEDE_PASS admitted=2 presented=1 discarded=1 transferred=1 ordered_callbacks=2 actual_wire=true scope=shm_fixture");
        return Ok(());
    }
    assert!(server.mailbox_submitted(b).is_err());
    assert!(server.discard_mailbox_frame(a).is_err());
    m.cancel_ready(b).unwrap();server.discard_mailbox_frame(b)?;
    assert!(server.complete_mailbox_frame(b).is_err());
    assert!(server.admit_mailbox_frame(b).is_err());
    let n=with_states(&root,|s|s.cached_state.get::<SurfaceAttributes>().current().frame_callbacks.len());
    assert_eq!(n,1);
    assert_eq!(server.frame_lease_stats().callbacks,0);
    m.presented(a,a.slot()).unwrap();server.complete_mailbox_frame(a)?;
    let deadline=Instant::now()+Duration::from_secs(8);
    while !path.join("lease-first-done").exists(){assert!(Instant::now()<deadline,"first: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
    std::fs::write(path.join("lease-third"),b"")?;
    until(&mut server,&mut fixture,"lease-third-committed",false)?;
    server.pump_mailbox()?;
    let c=m.begin().unwrap();server.admit_mailbox_frame(c)?;
    assert_eq!(server.cohorts.mailbox_frames[server.mailbox_index(c)?].as_ref().unwrap().callback_count,2);
    m.producer_ready(c).unwrap();server.mailbox_gpu_ready(c)?;
    m.submit(c).unwrap();server.mailbox_submitted(c)?;
    m.presented(c,c.slot()).unwrap();server.complete_mailbox_frame(c)?;
    let deadline=Instant::now()+Duration::from_secs(8);
    while !path.join("lease-done").exists(){assert!(Instant::now()<deadline,"retry: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
    let st=server.frame_lease_stats();
    assert_eq!((st.admitted,st.retired,st.discarded,st.requeued,st.callbacks),(3,2,1,1,3));
    assert!(!server.any_frame());
    println!("GRAFITO_REAL_MAILBOX_COHORTS_PASS admitted=3 presented=2 discarded=1 requeued=1 callbacks=3 lease_held=true stale_rejected=true unresolved_rejected=true actual_wire=true scope=shm_fixture_not_live_kms");
    Ok(())
}
