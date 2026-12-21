//! Frame submission is synchronous. Draw handles resolve against the same retained scene.
use super::*;
use std::collections::VecDeque;

pub(super) struct Frame<'a> {
    pub commands: &'a [Draw],
    pub regions: &'a [Rect],
}

pub(super) trait Backend {
    fn submit(
        &mut self,
        frame: Frame<'_>,
        scene: &mut Scene,
        stats: &mut Stats,
    ) -> Result<(), Error>;
}

impl Backend for Software {
    fn submit(
        &mut self,
        frame: Frame<'_>,
        scene: &mut Scene,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        // Retire a large backdrop after two seconds of active 60 Hz
        // rendering without a snapshot. Idle scenes do not schedule work.
        if self.scratch.capacity() >= 256 * 1024 {
            self.scratch_idle = self.scratch_idle.saturating_add(1);
            if self.scratch_idle >= 120 {
                self.scratch = Vec::new();
            }
        }
        if let Some(slide) = scene.damage.motion.take()
            && frame.regions == [slide.viewport]
            && scene.try_slide(frame.commands, &slide, stats, self)?
        {
            return Ok(());
        }
        for &area in frame.regions {
            scene.paint(frame.commands, area, stats, self)?;
        }
        Ok(())
    }
}

impl Scene {
    pub(super) fn submit(&mut self, regions: &[Rect], stats: &mut Stats) -> Result<(), Error> {
        let mut backend = std::mem::take(&mut self.software);
        let result = self.dispatch_frame(&mut backend, regions, stats);
        self.software = backend;
        result
    }

    pub(super) fn dispatch_frame(
        &mut self,
        backend: &mut impl Backend,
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

    /// Limit retained gradient and backdrop pixel storage per scene, in bytes.
    /// The default is 16 MiB. Zero disables reuse. Live group snapshots are separate.
    pub fn set_render_cache_budget(&mut self, bytes: usize) {
        self.software.limit = bytes / 4;
        self.software.trim(0);
    }

    /// Retained software gradient and backdrop pixel bytes.
    pub fn render_cache_bytes(&self) -> usize {
        self.software.bytes()
    }
}

#[derive(PartialEq)]
pub(super) struct Key(
    pub LinearGradient,
    pub u32,
    pub usize,
    pub usize,
    pub [i32; 3],
);

pub(super) struct Software {
    layers: VecDeque<(Key, Box<[u32]>)>,
    used: usize,
    scratch: Vec<u32>,
    scratch_idle: u8,
    limit: usize,
}
impl Default for Software {
    fn default() -> Self {
        Self {
            layers: VecDeque::new(),
            used: 0,
            scratch: Vec::new(),
            scratch_idle: 0,
            limit: 4 * 1024 * 1024,
        }
    }
}
impl Software {
    pub fn bytes(&self) -> usize {
        (self.used + self.scratch.capacity()) * 4
    }
    #[cfg(feature = "window")]
    pub(super) fn discard(&mut self) {
        self.trim(self.limit);
    }
    fn trim(&mut self, incoming: usize) {
        let available = self.limit.saturating_sub(incoming);
        if self.used + self.scratch.capacity() > available {
            self.scratch = Vec::new();
        }
        while self.used > available {
            self.used -= self.layers.pop_front().unwrap().1.len();
        }
    }
    pub fn snapshot(&mut self, count: usize, stats: &mut Stats) -> Vec<u32> {
        self.scratch_idle = 0;
        if self.scratch.capacity() >= count {
            stats.backdrop_hits += 1;
            std::mem::take(&mut self.scratch)
        } else {
            Vec::with_capacity(count)
        }
    }
    pub fn recycle(&mut self, mut pixels: Vec<u32>) {
        if pixels.capacity() <= self.limit - self.used
            && pixels.capacity() > self.scratch.capacity()
        {
            pixels.clear();
            self.scratch = pixels;
        }
    }
    pub fn layer(
        &mut self,
        key: Key,
        stats: &mut Stats,
        build: impl FnOnce() -> Box<[u32]>,
    ) -> Option<&[u32]> {
        let count = key.2.checked_mul(key.3)?;
        if count == 0 || count > self.limit.min(2_000_000) {
            return None;
        }
        if let Some(i) = self.layers.iter().position(|entry| entry.0 == key) {
            let entry = self.layers.remove(i).unwrap();
            self.layers.push_back(entry);
            stats.gradient_hits += 1;
        } else {
            self.trim(count);
            if self.layers.len() >= 128 {
                self.used -= self.layers.pop_front().unwrap().1.len();
            }
            self.layers.push_back((key, build()));
            self.used += count;
            stats.gradient_builds += 1;
        }
        Some(&self.layers.back().unwrap().1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backdrop_capacity_retires_after_idle_frames() {
        let mut scene = Scene::new(4, 4, 1.).unwrap();
        let mut backend = Software::default();
        let mut stats = scene.render().unwrap();
        backend.recycle(Vec::with_capacity(262144));
        for _ in 0..119 {
            backend
                .submit(
                    Frame {
                        commands: &[],
                        regions: &[],
                    },
                    &mut scene,
                    &mut stats,
                )
                .unwrap();
        }
        assert!(backend.bytes() >= 1048576);
        backend
            .submit(
                Frame {
                    commands: &[],
                    regions: &[],
                },
                &mut scene,
                &mut stats,
            )
            .unwrap();
        assert_eq!(backend.bytes(), 0);
    }
    #[test]
    fn failed_backend_preserves_commands_and_can_retry() {
        struct Reject;
        impl Backend for Reject {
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
