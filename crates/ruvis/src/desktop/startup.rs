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

impl Startup {
    pub(super) fn begin<'a>(
        scenes: impl IntoIterator<Item = &'a Scene>,
        proxy: EventLoopProxy<Message>,
    ) -> Self {
        let Some((adapter, effects, true)) = scenes.into_iter().find_map(Scene::startup_angle)
        else {
            return Self::default();
        };
        if ruvis_gles::prepare_window_display(adapter, effects, move |display| {
            let _ = proxy.send_event(Message::AngleReady(display));
        })
        .is_err()
        {
            return Self::default();
        }
        Self {
            pending: Some(adapter),
            lease: None,
        }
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
