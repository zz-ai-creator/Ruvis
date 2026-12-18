//! UI-thread window ownership and nonblocking presentation teardown.
use super::*;
use crate::ui::{
    SurfaceLayout, SurfaceTarget,
    surface::{Callback, Shared},
};
use ruvis_surface_win::Child;
use std::{
    collections::HashMap,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

// An idle event loop may have no redraws or active timers. Wake the owning
// host after release, even if a callback unwinds.
struct Completion(Arc<AtomicBool>, Wake);
impl Drop for Completion {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
        self.1.send(Message::SurfaceReleased);
    }
}
struct Mounted {
    child: Child,
    callback: Callback,
    target: SurfaceTarget,
    detach: Option<mpsc::Sender<()>>,
    finished: Arc<AtomicBool>,
}
impl Mounted {
    fn new(
        window: &Window,
        callback: Callback,
        layout: SurfaceLayout,
        wake: Wake,
    ) -> Result<Self, String> {
        let child = Child::new(window).map_err(|e| e.to_string())?;
        let target = SurfaceTarget {
            child: child.hwnd(),
            parent: child.parent(),
            shared: Arc::new(Shared {
                layout: RwLock::new(layout),
                alive: AtomicBool::new(true),
            }),
        };
        Self::place(&child, layout)?;
        let (tx, rx) = mpsc::channel();
        let mount = target.clone();
        let cb = callback.clone();
        let finished = Arc::new(AtomicBool::new(false));
        let completion = Completion(finished.clone(), wake);
        thread::Builder::new()
            .name("surface".into())
            .spawn(move || {
                let _completion = completion;
                let mut f = cb.lock().unwrap_or_else(|e| e.into_inner());
                f(Some(mount));
                let _ = rx.recv();
                f(None);
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            child,
            callback,
            target,
            detach: Some(tx),
            finished,
        })
    }
    fn place(child: &Child, layout: SurfaceLayout) -> Result<(), String> {
        if layout.visible {
            let [l, t, w, h] = layout.local_clip();
            child
                .place(layout.pixels(), [l, t, l + w, t + h])
                .map_err(|e| e.to_string())?;
        } else {
            child.hide();
        }
        Ok(())
    }
    fn update(&self, layout: SurfaceLayout) -> Result<(), String> {
        if self.target.layout() != layout {
            Self::place(&self.child, layout)?;
            *self
                .target
                .shared
                .layout
                .write()
                .unwrap_or_else(|e| e.into_inner()) = layout;
        }
        Ok(())
    }
    fn retire(&mut self) {
        if self.detach.is_some() {
            self.child.hide();
            self.target
                .shared
                .layout
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .visible = false;
            self.target.shared.alive.store(false, Ordering::Release);
            self.detach.take();
        }
    }
}
impl Drop for Mounted {
    fn drop(&mut self) {
        self.retire();
    }
}

#[derive(Default)]
pub(super) struct Targets {
    items: HashMap<Handle, Mounted>,
    pub(super) closing: bool,
}
impl Targets {
    pub(super) fn sync(&mut self, scene: &Scene, w: &Window, wake: &Wake) -> Result<(), String> {
        if self.closing {
            return Ok(());
        }
        for (&h, m) in &mut self.items {
            if !scene
                .surfaces
                .get(&h)
                .is_some_and(|s| Arc::ptr_eq(&s.callback, &m.callback))
            {
                m.retire();
            }
        }
        for (&h, s) in &scene.surfaces {
            let mut l = scene.surface_layout(h).ok_or("Invalid surface node")?;
            l.visible &= w.is_visible() != Some(false) && w.is_minimized() != Some(true);
            if let Some(m) = self.items.get(&h) {
                if m.detach.is_some() {
                    if m.finished.load(Ordering::Acquire) {
                        return Err("Presentation callback terminated".into());
                    }
                    m.update(l)?;
                }
            } else if l.visible {
                self.items
                    .insert(h, Mounted::new(w, s.callback.clone(), l, wake.clone())?);
            }
        }
        Ok(())
    }
    pub(super) fn hide(&self) {
        for m in self.items.values() {
            m.child.hide();
            m.target
                .shared
                .layout
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .visible = false;
        }
    }
    pub(super) fn close(&mut self) {
        self.closing = true;
        for m in self.items.values_mut() {
            m.retire()
        }
    }
    pub(super) fn ready(&self) -> bool {
        self.items.is_empty()
    }
    pub(super) fn poll(&mut self, window: &Window) -> Option<Instant> {
        let mut pending = false;
        let old = self.items.len();
        self.items.retain(|_, m| {
            if m.detach.is_some() {
                return true;
            }
            if m.finished.load(Ordering::Acquire) {
                return false;
            }
            pending = true;
            true
        });
        if old != self.items.len() && !self.closing {
            window.request_redraw();
        }
        pending.then(|| Instant::now() + Duration::from_millis(4))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Surface as Presentation, Visual, taffy::prelude::*};
    #[test]
    #[ignore = "Requires an interactive Windows desktop"]
    fn bitmap_worker_redraw() {
        use crate::ui::SurfaceBitmap;
        let mut scene = Scene::new(120, 80, 1.).unwrap();
        let h = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(120.),
                        height: length(80.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let mut sender = Some(tx);
        let mut received = false;
        run_with_frame_at_scale(
            "Bitmap presentation",
            scene,
            1.,
            |_, _| {},
            move |s| {
                if let Ok(frame) = rx.try_recv() {
                    s.set_surface_bitmap(h, Some(frame)).unwrap();
                }
            },
            |s, _, wake| {
                if let Some(tx) = sender.take() {
                    let proxy = wake.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(150));
                        tx.send(SurfaceBitmap::rgba8(1, 1, vec![255, 0, 0, 255]).unwrap())
                            .unwrap();
                        assert!(proxy.request_redraw());
                        thread::sleep(Duration::from_secs(3));
                        proxy.close();
                    });
                } else if s.surface_layout(h).is_some_and(|l| l.visible) {
                    received = true;
                    wake.close();
                }
            },
        )
        .unwrap();
        assert!(received);
    }
    #[test]
    #[ignore = "Requires an interactive Windows desktop"]
    fn window_mount_resize_visibility_and_release() {
        let mut scene = Scene::new(320, 200, 1.).unwrap();
        let style = |w: f32| Style {
            size: Size {
                width: length(w),
                height: length(80.),
            },
            ..Default::default()
        };
        let h = scene
            .append(scene.root(), style(120.), Visual::Empty)
            .unwrap();
        let ui = thread::current().id();
        let (tx, rx) = mpsc::channel();
        let (released, done) = mpsc::channel();
        let (change, changes) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let (events, observed) = mpsc::channel();
        let mut mounted = None;
        scene
            .set_surface(
                h,
                Some(Presentation::new(move |target| {
                    assert_ne!(thread::current().id(), ui);
                    if let Some(t) = target {
                        assert_ne!(t.parent_hwnd(), 0);
                        assert_ne!(t.hwnd(), 0);
                        assert_ne!(t.parent_hwnd(), t.hwnd());
                        mounted = Some(t.clone());
                        tx.send(t).unwrap();
                    } else {
                        let t = mounted.take().unwrap();
                        assert!(!t.is_alive());
                        assert!(!t.layout().visible);
                        released.send(()).unwrap();
                        // The UI thread must continue running while a presenter releases.
                        wait.recv_timeout(Duration::from_secs(4)).unwrap();
                    }
                })),
            )
            .unwrap();
        scene
            .timer(h, Duration::from_millis(10), true, |_, _| {})
            .unwrap();
        let start = Instant::now();
        let mut phase = 0;
        let mut target = None;
        run_with_frame_at_scale(
            "Surface lifecycle",
            scene,
            1.,
            |_, _| {},
            move |scene| {
                if let Ok(value) = changes.try_recv() {
                    match value {
                        0 => scene.set_surface(h, None).unwrap(),
                        1 | 2 => {
                            let events = events.clone();
                            scene
                                .set_surface(
                                    h,
                                    Some(Presentation::new(move |t| {
                                        events.send((value, t)).unwrap();
                                    })),
                                )
                                .unwrap()
                        }
                        _ => unreachable!(),
                    }
                }
            },
            |_, _, wake| {
                if start.elapsed() > Duration::from_secs(8) {
                    wake.close();
                    return;
                }
                if target.is_none() {
                    target = rx.try_recv().ok();
                }
                let Some(t) = &target else { return };
                let l = t.layout();
                match phase {
                    0 if l.visible && l.pixels() == [0, 0, 120, 80] => {
                        phase = 1;
                        wake.update(move || vec![Change::Layout(h, Box::new(style(180.)))]);
                    }
                    1 if l.pixels() == [0, 0, 180, 80] => {
                        phase = 2;
                        wake.update(move || {
                            vec![Change::Layout(
                                h,
                                Box::new(Style {
                                    display: Display::None,
                                    ..Default::default()
                                }),
                            )]
                        });
                    }
                    2 if !l.visible => {
                        phase = 3;
                        wake.update(move || vec![Change::Layout(h, Box::new(style(160.)))]);
                    }
                    3 if l.visible && l.pixels() == [0, 0, 160, 80] => {
                        phase = 4;
                        change.send(1).unwrap();
                    }
                    4 if done.try_recv().is_ok() => {
                        assert!(!t.is_alive());
                        assert!(observed.try_recv().is_err());
                        resume.send(()).unwrap();
                        phase = 5;
                    }
                    5 if matches!(observed.try_recv(), Ok((1, Some(_)))) => {
                        change.send(0).unwrap();
                        phase = 6;
                    }
                    6 if matches!(observed.try_recv(), Ok((1, None))) => {
                        change.send(2).unwrap();
                        phase = 7;
                    }
                    7 if matches!(observed.try_recv(), Ok((2, Some(_)))) => {
                        phase = 8;
                        wake.close();
                    }
                    _ => {}
                }
            },
        )
        .unwrap();
        assert_eq!(phase, 8);
        assert!(matches!(observed.try_recv(), Ok((2, None))));
        assert!(!target.unwrap().is_alive());
    }
}
