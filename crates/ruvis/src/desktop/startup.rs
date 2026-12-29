//! One exclusive Skia GPU reservation per desktop event loop. A software
//! sibling can present while the GPU worker owns the display.
use super::*;
use crate::ui::DisplayLease;
use std::rc::Rc;

#[derive(Clone, Default)]
pub(super) struct Startup {
    // Some(None) denotes an in-flight preparation on the default adapter.
    pending: Option<Option<u64>>,
    pub(super) retained: Option<Option<u64>>,
    pub(super) lease: Option<Rc<DisplayLease>>,
}

/// The worker can start before winit and font setup. Only the completed
/// display waits for a proxy. Dropping the sender on build failure releases it.
pub(super) struct Preparation {
    adapter: Option<u64>,
    notify: std::sync::mpsc::Sender<EventLoopProxy<Message>>,
}

// Keep at most two idle adapters. Never move contexts or window surfaces.
pub(super) struct Idle<T>(pub(super) Vec<(Instant, Option<u64>, T)>);
impl<T> Idle<T> {
    pub(super) fn expire(&mut self, now: Instant) -> Option<Instant> {
        self.0.retain(|e| e.0 > now);
        self.0.iter().map(|e| e.0).min()
    }
    pub(super) fn remove(&mut self, key: Option<u64>) {
        self.0.retain(|e| e.1 != key)
    }
    pub(super) fn insert(&mut self, lease: (Instant, Option<u64>, T)) {
        self.remove(lease.1);
        self.0.push(lease);
        self.0.sort_by_key(|e| e.0);
        if self.0.len() > 2 {
            self.0.remove(0);
        }
    }
}
fn plan(requests: impl Iterator<Item = (Option<u64>, bool, bool)>) -> Option<(Option<u64>, bool)> {
    let mut eligible = requests.filter(|r| r.2);
    let (adapter, fx, _) = eligible.next()?;
    Some((adapter, fx || eligible.any(|r| r.0 == adapter && r.1)))
}
impl Preparation {
    pub(super) fn begin<'a>(scenes: impl IntoIterator<Item = &'a Scene>) -> Option<Self> {
        let (adapter, effects) = plan(scenes.into_iter().filter_map(Scene::startup_skia_gpu))?;
        Self::start(adapter, effects)
    }

    pub(super) fn start(adapter: Option<u64>, effects: bool) -> Option<Self> {
        let (notify, receiver) = std::sync::mpsc::channel::<EventLoopProxy<Message>>();
        ruvis_skia::prepare_window_display(adapter, effects, move |display| {
            if let Ok(proxy) = receiver.recv() {
                let _ = proxy.send_event(Message::SkiaGpuReady(display));
            }
        })
        .ok()?;
        Some(Self { adapter, notify })
    }

    pub(super) fn attach(self, proxy: EventLoopProxy<Message>) -> Startup {
        Startup {
            pending: self.notify.send(proxy).ok().map(|()| self.adapter),
            retained: None,
            lease: None,
        }
    }
}

impl Startup {
    // No worker can be reserved while another adapter is live. A cold
    // foreground open still gets one software frame in progressive mode.
    pub(super) fn handoff(&self, scene: &Scene) -> bool {
        !self.pending()
            && !scene.skia_gpu_reset
            && scene.software_start_allowed()
            && matches!(scene.startup_skia_gpu(), Some((key, _, true)) if Some(key) != self.retained)
    }
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn ready(&mut self, scene: &Scene, lease: Option<Rc<DisplayLease>>) {
        if let Some(adapter) = self.pending.take()
            && scene
                .startup_skia_gpu()
                .is_some_and(|(id, _, _)| id == adapter)
        {
            self.lease = lease;
        }
    }
    pub(super) fn waiting(&self, scene: &Scene) -> bool {
        self.pending.is_some() && scene.startup_skia_gpu().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_deadlines_and_adapter_selection() {
        let now = Instant::now();
        let later = now + std::time::Duration::from_secs(1);
        let mut idle = Idle(Vec::new());
        idle.insert((now, None, 0));
        idle.insert((later, Some(1), 1));
        idle.insert((later, Some(2), 2));
        idle.insert((later, Some(1), 3));
        assert_eq!(idle.expire(now), Some(later));
        assert_eq!(idle.0, [(later, Some(2), 2), (later, Some(1), 3)]);
        idle.remove(Some(1));
        assert_eq!(idle.expire(later), None);
        assert_eq!(
            plan(
                [
                    (None, true, false),
                    (Some(1), false, true),
                    (None, true, true)
                ]
                .into_iter()
            ),
            Some((Some(1), false))
        );
        assert_eq!(
            plan([(None, false, true), (None, true, true)].into_iter()),
            Some((None, true))
        );
    }
    #[test]
    fn delay_counts_only_committed_frames() {
        let mut s = Scene::new(2, 2, 1.).unwrap();
        s.prefer_skia_gpu(true);
        s.set_skia_gpu_start_delay(2);
        assert_eq!(s.startup_skia_gpu(), None);
        assert!(s.defer_skia_gpu());
        s.presented_skia_gpu_delay();
        assert_eq!(s.startup_skia_gpu(), None);
        s.presented_skia_gpu_delay();
        assert_eq!(s.startup_skia_gpu(), Some((None, false, true)));
    }
    #[test]
    fn no_worker_for_software_disabled_or_deferred_startup() {
        let mut scene = Scene::new(2, 2, 1.).unwrap();
        assert!(Preparation::begin([&scene]).is_none());
        scene.prefer_skia_gpu(true);
        scene.set_skia_gpu_prewarm(false);
        assert!(Preparation::begin([&scene]).is_none());
        scene.set_skia_gpu_prewarm(true);
        scene.set_skia_gpu_start_delay(1);
        assert!(Preparation::begin([&scene]).is_none());
    }

    #[test]
    fn abandoning_event_loop_creation_disconnects_worker() {
        let (notify, receiver) = std::sync::mpsc::channel();
        drop(Preparation {
            adapter: None,
            notify,
        });
        assert!(matches!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn progressive_only_defers_cold_eligible_windows() {
        let mut s = Scene::new(2, 2, 1.).unwrap();
        let mut startup = Startup::default();
        s.prefer_skia_gpu(true);
        assert!(!startup.handoff(&s));
        s.set_progressive_start(true);
        assert!(startup.handoff(&s));
        startup.retained = Some(None);
        assert!(!startup.handoff(&s));
        s.set_skia_gpu_adapter(Some(7));
        assert!(startup.handoff(&s));
        startup.retained = None;
        s.set_skia_gpu_prewarm(false);
        assert!(!startup.handoff(&s));
        s.set_skia_gpu_prewarm(true);
        s.request_skia_gpu_reset();
        assert!(!startup.handoff(&s));
    }

    #[test]
    fn failed_worker_releases_the_foreground_open() {
        let mut s = Scene::new(2, 2, 1.).unwrap();
        let mut startup = Startup {
            pending: Some(None),
            retained: None,
            lease: None,
        };
        assert!(!startup.waiting(&s));
        s.prefer_skia_gpu(true);
        assert_eq!(s.startup_skia_gpu(), Some((None, false, true)));
        assert!(startup.waiting(&s));
        assert!(!s.software_start_allowed());
        s.set_progressive_start(true);
        assert!(s.software_start_allowed());
        s.set_skia_gpu_adapter(Some(17));
        assert!(startup.waiting(&s));
        startup.ready(&s, None);
        assert!(!startup.waiting(&s));
        s.set_skia_gpu_prewarm(false);
        assert_eq!(s.startup_skia_gpu(), Some((Some(17), false, false)));
    }
}
