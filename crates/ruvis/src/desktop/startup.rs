//! One exclusive ANGLE reservation per desktop event loop. A software
//! sibling can present while the GPU worker owns the display.
use super::*;
use crate::ui::DisplayLease;
use std::rc::Rc;

#[derive(Clone, Default)]
pub(super) struct Startup {
    // Some(None) denotes an in-flight preparation on the default adapter.
    pending: Option<Option<u64>>,
    pub(super) lease: Option<Rc<DisplayLease>>,
}

/// The worker can start before winit and font setup. Only the completed
/// display waits for a proxy. Dropping the sender on build failure releases it.
pub(super) struct Preparation {
    adapter: Option<u64>,
    notify: std::sync::mpsc::Sender<EventLoopProxy<Message>>,
}

impl Preparation {
    pub(super) fn begin<'a>(scenes: impl IntoIterator<Item = &'a Scene>) -> Option<Self> {
        let (adapter, effects, true) = scenes.into_iter().find_map(Scene::startup_angle)? else {
            return None;
        };
        let (notify, receiver) = std::sync::mpsc::channel::<EventLoopProxy<Message>>();
        ruvis_gles::prepare_window_display(adapter, effects, move |display| {
            if let Ok(proxy) = receiver.recv() {
                let _ = proxy.send_event(Message::AngleReady(display));
            }
        })
        .ok()?;
        Some(Self { adapter, notify })
    }

    pub(super) fn attach(self, proxy: EventLoopProxy<Message>) -> Startup {
        Startup {
            pending: self.notify.send(proxy).ok().map(|()| self.adapter),
            lease: None,
        }
    }
}

impl Startup {
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn ready(&mut self, scene: &Scene, lease: Option<Rc<DisplayLease>>) {
        if let Some(adapter) = self.pending.take()
            && scene
                .startup_angle()
                .is_some_and(|(id, _, _)| id == adapter)
        {
            self.lease = lease;
        }
    }
    pub(super) fn waiting(&self, scene: &Scene) -> bool {
        self.pending.is_some() && scene.startup_angle().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delay_counts_only_committed_frames() {
        let mut s = Scene::new(2, 2, 1.).unwrap();
        s.prefer_angle(true);
        s.set_angle_start_delay(2);
        assert_eq!(s.startup_angle(), None);
        assert!(s.defer_angle());
        s.presented_angle_delay();
        assert_eq!(s.startup_angle(), None);
        s.presented_angle_delay();
        assert_eq!(s.startup_angle(), Some((None, false, true)));
    }
    #[test]
    fn no_worker_for_software_disabled_or_deferred_startup() {
        let mut scene = Scene::new(2, 2, 1.).unwrap();
        assert!(Preparation::begin([&scene]).is_none());
        scene.prefer_angle(true);
        scene.set_angle_prewarm(false);
        assert!(Preparation::begin([&scene]).is_none());
        scene.set_angle_prewarm(true);
        scene.set_angle_start_delay(1);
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
    fn failed_worker_releases_the_foreground_open() {
        let mut s = Scene::new(2, 2, 1.).unwrap();
        let mut startup = Startup {
            pending: Some(None),
            lease: None,
        };
        assert!(!startup.waiting(&s));
        s.prefer_angle(true);
        assert_eq!(s.startup_angle(), Some((None, false, true)));
        assert!(startup.waiting(&s));
        assert!(!s.software_start_allowed());
        s.set_progressive_start(true);
        assert!(s.software_start_allowed());
        s.set_angle_adapter(Some(17));
        assert!(startup.waiting(&s));
        startup.ready(&s, None);
        assert!(!startup.waiting(&s));
        s.set_angle_prewarm(false);
        assert_eq!(s.startup_angle(), Some((Some(17), false, false)));
    }
}
