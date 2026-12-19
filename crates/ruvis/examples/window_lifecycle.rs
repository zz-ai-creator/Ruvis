//! Open an owned modal at runtime and close the group after both windows present.
use ruvis::{
    desktop::{WindowCommand, WindowSpec, run_windows},
    ui::{Change, Ink, Scene, Visual},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
fn window(title: &str, color: u32) -> WindowSpec {
    let mut scene = Scene::new(360, 220, 1.).unwrap();
    scene
        .apply(vec![Change::Visual(
            scene.root(),
            Visual::Panel(Ink::Rgb(color), 0.),
        )])
        .unwrap();
    WindowSpec::new(title, scene)
}
fn main() {
    let mut parent = window("Owner", 0x254464);
    let presented = Arc::new(AtomicBool::new(false));
    let check = presented.clone();
    let mut launched = false;
    parent.presented = Box::new(move |_, _, wake| {
        if core::mem::replace(&mut launched, true) {
            return;
        }
        assert!(wake.command(WindowCommand::Limits(Some([200, 120]), Some([800, 600]))));
        assert!(wake.command(WindowCommand::Resizable(true)));
        let owner = wake.clone();
        let flag = presented.clone();
        assert!(wake.open_window(true, true, move || {
            let mut child = window("Owned", 0x357645);
            child.presented = Box::new(move |scene, _, _| {
                assert!(scene.physical_size().into_iter().all(|v| v > 0));
                if !flag.swap(true, Ordering::SeqCst) {
                    assert!(owner.close());
                }
            });
            child
        }));
    });
    run_windows(vec![parent]).unwrap();
    assert!(check.load(Ordering::SeqCst));
    println!("Owner and modal presented and closed");
}
