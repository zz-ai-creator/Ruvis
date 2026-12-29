//! Verify window-local suspension, timer delivery and the first restored frame.
use ruvis::{
    desktop::{WindowCommand, WindowSpec, run_windows},
    ui::{Change, Ink, Scene, Visual},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc,
    },
    thread,
    time::Duration,
};

fn main() {
    let adapter = std::env::args().nth(1).map(|a| a.parse::<u64>().unwrap());
    let mut scene = Scene::new(480, 320, 1.).unwrap();
    #[cfg(feature = "skia-gpu")]
    {
        scene.set_skia_gpu_adapter(adapter);
        scene.prefer_skia_gpu(adapter.is_some());
        scene.set_skia_gpu_readback(true);
    }
    if adapter.is_none() {
        scene.set_direct_present(false);
    }
    let root = scene.root();
    let timer = Arc::new(AtomicUsize::default());
    let ticks = timer.clone();
    scene
        .timer(root, Duration::from_millis(50), true, move |_, _| {
            ticks.fetch_add(1, SeqCst);
        })
        .unwrap();
    let mut target = WindowSpec::new("Restore", scene);
    let mut peer = WindowSpec::new("Peer", Scene::new(260, 160, 1.).unwrap());
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    let frames = Arc::new(AtomicUsize::default());
    let count = frames.clone();
    let phase = Arc::new(AtomicUsize::default());
    let status = phase.clone();
    const COLOR: u32 = 0x356589;
    target.presented = Box::new(move |s, stats, wake| {
        #[cfg(feature = "skia-gpu")]
        assert_eq!(stats.gpu_renderer.is_some(), adapter.is_some());
        #[cfg(not(feature = "skia-gpu"))]
        assert!(adapter.is_none());
        if count.fetch_add(1, SeqCst) == 0 {
            #[cfg(feature = "skia-gpu")]
            println!("Renderer {:?}", stats.gpu_renderer);
            let _ = stats;
            tx.send((true, wake.clone())).unwrap();
        }
        if status.load(SeqCst) > 0 {
            let [width, height] = s.physical_size();
            assert_eq!(s.pixels().len(), (width * height) as usize);
            assert!(s.pixels().iter().all(|p| p & 0xffffff == COLOR));
            if status.load(SeqCst) == 1 {
                status.store(2, SeqCst);
                wake.resize(520, 340);
            } else if s
                .logical_size()
                .into_iter()
                .zip([520., 340.])
                .all(|(a, b)| (a - b).abs() < 1.)
            {
                status.store(3, SeqCst);
            }
        }
    });
    let peers = Arc::new(AtomicUsize::default());
    let peer_count = peers.clone();
    peer.presented = Box::new(move |_, _, w| {
        if peer_count.fetch_add(1, SeqCst) == 0 {
            tx2.send((false, w.clone())).unwrap();
        }
    });
    let worker = thread::spawn(move || {
        let (first, a) = rx.recv().unwrap();
        let (_, b) = rx.recv().unwrap();
        let (primary, other) = if first { (a, b) } else { (b, a) };
        let sleep = |ms| thread::sleep(Duration::from_millis(ms));
        primary.command(WindowCommand::Minimize(true));
        sleep(450);
        let before = (frames.load(SeqCst), timer.load(SeqCst), peers.load(SeqCst));
        primary.update(move || vec![Change::Visual(root, Visual::Panel(Ink::Rgb(COLOR), 0.))]);
        for _ in 0..8 {
            primary.request_redraw();
            other.request_redraw();
            sleep(60);
        }
        let quiet = before.0 == frames.load(SeqCst);
        let awake = before.1 < timer.load(SeqCst) && before.2 < peers.load(SeqCst);
        phase.store(1, SeqCst);
        primary.command(WindowCommand::Minimize(false));
        for _ in 0..100 {
            if phase.load(SeqCst) == 3 {
                break;
            }
            sleep(50);
        }
        primary.close();
        other.close();
        assert!(quiet && awake);
        assert_eq!(phase.load(SeqCst), 3);
    });
    run_windows(vec![target, peer]).unwrap();
    worker.join().unwrap();
}
