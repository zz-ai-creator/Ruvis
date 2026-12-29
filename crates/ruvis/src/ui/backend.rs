//! Frame submission is synchronous. Draw handles resolve against the same retained scene.
use super::*;

pub(super) struct Frame<'a> {
    pub commands: &'a [Draw],
    pub regions: &'a [Rect],
}

#[cfg(any(test, feature = "vulkan"))]
pub(super) trait RenderBackend {
    fn submit(
        &mut self,
        frame: Frame<'_>,
        scene: &mut Scene,
        stats: &mut Stats,
    ) -> Result<(), Error>;
}

impl Scene {
    pub(super) fn submit(&mut self, regions: &[Rect], stats: &mut Stats) -> Result<(), Error> {
        self.submit_raster(regions, stats, None)
    }

    /// Skia is the UI rasterizer. Disabling direct mode requests an owned buffer.
    pub fn set_skia_renderer(&mut self, enable: bool) {
        if !enable {
            self.set_direct_present(false);
        }
    }

    /// Draw CPU frames directly into the window buffer (default).
    /// Disable before launching a window if each presented callback needs
    /// [`Scene::pixels`]. Headless [`Scene::render`] always provides owned pixels.
    pub fn set_direct_present(&mut self, enable: bool) {
        if self.direct_present == enable {
            return;
        }
        self.direct_present = enable;
        if enable {
            self.pixels = Vec::new();
        } else {
            self.resize_backing();
        }
        self.retained = Default::default();
        self.invalidate_layers();
    }

    /// Keep the next successfully presented desktop frame available to
    /// [`Scene::pixels`] and [`Scene::save`]. Request a redraw separately.
    /// On GPU this requires synchronous readback. A later direct CPU frame
    /// releases the snapshot. Copy the bytes in the callback to keep them.
    #[cfg(feature = "window")]
    pub fn request_frame_pixels(&mut self) {
        self.capture_next = true;
    }

    #[cfg(feature = "window")]
    pub(crate) fn needs_frame_pixels(&self) -> bool {
        #[cfg(all(feature = "inspector-live", not(target_arch = "wasm32")))]
        if self.inspect_capture_pending() {
            return true;
        }
        #[cfg(all(
            feature = "vulkan",
            any(windows, target_os = "macos", target_os = "linux")
        ))]
        if self.readback {
            return true;
        }
        self.capture_next
    }

    #[cfg(feature = "window")]
    pub(crate) fn direct_cpu_frame(&self) -> bool {
        self.direct_present && !self.needs_frame_pixels()
    }

    /// Render to the caller's packed XRGB buffer. Only pass preserved=true if
    /// its contents match this scene's last successful frame at this size.
    /// After presentation failure pass false on the next call.
    pub fn render_into_xrgb(
        &mut self,
        target: &mut [u32],
        preserved: bool,
    ) -> Result<Stats, Error> {
        if target.len() != self.width as usize * self.height as usize {
            return Err(Error::Surface);
        }
        self.run_frames();
        self.render_borrowed(target, preserved)
    }

    pub(crate) fn render_borrowed(
        &mut self,
        target: &mut [u32],
        preserved: bool,
    ) -> Result<Stats, Error> {
        if target.len() != self.width as usize * self.height as usize {
            return Err(Error::Surface);
        }
        if !preserved || !self.pixels.is_empty() || !self.retained.active {
            self.retained = Default::default();
            self.invalidate_layers();
        }
        self.pixels = Vec::new();
        self.render_to(|s, r, stats| s.submit_raster(r, stats, Some(target)))
    }

    fn submit_raster(
        &mut self,
        regions: &[Rect],
        stats: &mut Stats,
        target: Option<&mut [u32]>,
    ) -> Result<(), Error> {
        if target.as_ref().map_or(self.pixels.len(), |t| t.len())
            != self.width as usize * self.height as usize
        {
            return Err(Error::Surface);
        }
        let mut owned = std::mem::take(&mut self.pixels);
        let pixels = target.unwrap_or(&mut owned);
        let mut retained = std::mem::take(&mut self.retained);
        retained.budget = self.cache_limit * 4;
        let commands = std::mem::take(&mut self.list);
        let result = retained.paint(
            Frame {
                commands: &commands,
                regions,
            },
            self,
            stats,
            pixels,
        );
        self.list = commands;
        self.pixels = owned;
        match result {
            Ok(()) => {
                self.retained = retained;
                Ok(())
            }
            Err(e) => {
                self.invalidate_layers();
                Err(e)
            }
        }
    }

    #[cfg(any(test, feature = "vulkan"))]
    pub(super) fn dispatch_frame(
        &mut self,
        backend: &mut impl RenderBackend,
        regions: &[Rect],
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let commands = std::mem::take(&mut self.list);
        let result = backend.submit(
            Frame {
                commands: &commands,
                regions,
            },
            self,
            stats,
        );
        self.list = commands;
        result
    }

    /// Limit retained recordings and backdrop storage per scene, in bytes.
    /// The default is 16 MiB. Zero disables reuse. Live group snapshots are separate.
    pub fn set_render_cache_budget(&mut self, bytes: usize) {
        if bytes / 4 < self.cache_limit {
            self.gradients.trim(bytes / 4 * 4);
        }
        if self.render_cache_bytes() > bytes / 4 * 4 || (bytes < 4 && self.cache_limit != 0) {
            self.retained = Default::default();
            self.invalidate_layers();
        }
        self.cache_limit = bytes / 4;
    }

    /// Estimated Skia recording and retained backdrop bytes.
    pub fn render_cache_bytes(&self) -> usize {
        self.retained.bytes() + self.gradients.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_cpu_presentation_keeps_pixels_only_when_requested() {
        let mut scene = Scene::new(160, 90, 1.).unwrap();
        assert!(scene.direct_present);
        assert_eq!(scene.pixels.capacity(), 0);
        scene.resize(3840, 2160, 1.25).unwrap();
        assert_eq!(scene.pixels.capacity(), 0);
        scene.resize(160, 90, 1.).unwrap();
        let mut target = vec![0; 160 * 90];
        scene.render_into_xrgb(&mut target, false).unwrap();
        assert_eq!(scene.pixels.capacity(), 0);
        assert!(target.iter().all(|&p| p == 0xffffff));
        scene.render().unwrap();
        assert_eq!(scene.pixels(), target);
        target.fill(0);
        scene.render_into_xrgb(&mut target, true).unwrap();
        assert_eq!(scene.pixels.capacity(), 0);
        assert!(target.iter().all(|&p| p == 0xffffff));
        scene.set_direct_present(false);
        scene.render().unwrap();
        assert_eq!(scene.pixels(), target);
        scene.set_direct_present(true);
        assert_eq!(scene.pixels.capacity(), 0);
    }
    #[test]
    #[cfg(feature = "window")]
    fn frame_capture_is_explicit_and_does_not_change_the_window_policy() {
        let mut scene = Scene::new(120, 80, 1.).unwrap();
        assert!(scene.direct_cpu_frame());
        scene
            .request_frame(scene.root(), |s, _| s.request_frame_pixels())
            .unwrap();
        scene.run_frames();
        assert!(!scene.direct_cpu_frame());
        assert!(scene.needs_frame_pixels());
        assert!(scene.pixels().is_empty());
        scene.render_owned().unwrap();
        assert_eq!(scene.pixels().len(), 120 * 80);
        scene.capture_next = false;
        assert!(scene.direct_cpu_frame());
        scene.set_direct_present(false);
        assert!(!scene.direct_cpu_frame());
        assert!(!scene.needs_frame_pixels());
    }
    #[test]
    fn frame_callbacks_run_before_buffer_selection_once_per_frame() {
        let mut scene = Scene::new(12, 10, 1.).unwrap();
        scene
            .request_frame(scene.root(), |s, _| {
                s.resize(20, 14, 1.).unwrap();
                s.request_frame(s.root(), |s, _| s.resize(16, 12, 1.).unwrap())
                    .unwrap();
            })
            .unwrap();
        scene.render().unwrap();
        assert_eq!(scene.pixels().len(), 20 * 14);
        assert!(scene.frame_pending());
        // The second callback changed the viewport. Reject the stale target
        // without modifying the caller's pixels or losing pending damage.
        let mut old = vec![7; 20 * 14];
        assert!(matches!(
            scene.render_into_xrgb(&mut old, true),
            Err(Error::Surface)
        ));
        assert!(old.iter().all(|&p| p == 7));
        assert!(!scene.frame_pending());
        scene
            .request_frame(scene.root(), |s, _| {
                s.set_direct_present(false);
                s.apply(vec![Change::Visual(
                    s.root(),
                    Visual::Panel(Ink::Rgb(0x31589c), 0.),
                )])
                .unwrap();
            })
            .unwrap();
        let mut target = vec![0; 16 * 12];
        scene.render_into_xrgb(&mut target, true).unwrap();
        assert!(scene.pixels().is_empty());
        assert!(target.iter().all(|&p| p & 0xffffff == 0x31589c));
        scene.render().unwrap();
        assert_eq!(scene.pixels(), target);
    }

    #[test]
    fn shrinking_a_virtual_view_releases_large_tables_and_preserves_handles() {
        use taffy::prelude::percent;
        let mut scene = Scene::new(2400, 1600, 1.).unwrap();
        let grid = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: percent(1.),
                        height: percent(1.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let mut table = VirtualGrid::new(1_000_000, 100, 32., 120.).unwrap();
        table.frozen = [1, 1];
        scene
            .virtual_grid(grid, "Records", table, move |[r, c]| format!("{r}-{c}"))
            .unwrap();
        scene.render().unwrap();
        let before = (scene.nodes.capacity(), scene.list.capacity());
        assert!(scene.nodes.len() >= 2000);
        let removed = scene.display_list().last().unwrap().node;
        for (w, h) in [(1900, 1300), (1400, 900), (900, 640), (480, 320)] {
            scene.resize(w, h, 1.).unwrap();
            scene.render().unwrap();
        }
        assert!(scene.nodes.capacity() < before.0 / 2);
        assert!(scene.list.capacity() < before.1 / 2);
        assert_eq!(scene.check(removed), Err(Error::Stale));
        assert!(scene.grid_cells(grid).unwrap().count() >= 40);
        let reference = scene.pixels().to_vec();
        scene.resize(2400, 1600, 1.).unwrap();
        scene.render().unwrap();
        assert_eq!(scene.check(removed), Err(Error::Stale));
        scene.resize(480, 320, 1.).unwrap();
        scene.render().unwrap();
        assert!(reference == scene.pixels());
    }
    #[test]
    fn skia_records_release_on_pressure() {
        let mut scene = Scene::new(128, 96, 1.).unwrap();
        scene
            .append(
                scene.root(),
                Style {
                    size: taffy::Size {
                        width: taffy::prelude::length(64.),
                        height: taffy::prelude::length(64.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0x223344), 5.),
            )
            .unwrap();
        scene.render().unwrap();
        assert!(scene.render_cache_bytes() > 0);
        let expected = scene.pixels().to_vec();
        scene.trim_window_caches();
        assert_eq!(scene.render_cache_bytes(), 0);
        scene.render().unwrap();
        assert_eq!(scene.pixels(), expected);
    }
    #[test]
    fn failed_backend_preserves_commands_and_can_retry() {
        struct Reject;
        impl RenderBackend for Reject {
            fn submit(
                &mut self,
                frame: Frame<'_>,
                scene: &mut Scene,
                _: &mut Stats,
            ) -> Result<(), Error> {
                assert_eq!(frame.commands[0].node, scene.root());
                assert_eq!(frame.regions.len(), 1);
                Err(Error::Surface)
            }
        }
        let mut scene = Scene::new(20, 20, 1.).unwrap();
        let mut stats = scene.render().unwrap();
        let commands = scene.display_list().to_vec();
        let regions = stats.regions.clone();
        assert_eq!(
            scene.dispatch_frame(&mut Reject, &regions, &mut stats),
            Err(Error::Surface)
        );
        assert_eq!(scene.display_list(), commands);
        scene.submit(&regions, &mut stats).unwrap();
        assert_eq!(scene.display_list(), commands);
    }
}
