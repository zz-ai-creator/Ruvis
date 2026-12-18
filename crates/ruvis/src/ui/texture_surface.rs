//! Render-thread texture handoffs.
use super::*;
use crate::texture::{Acquire, Consumer, Frame, Outcome, Reject, SyncBackend};
use ruvis_gles::texture::Access;
pub use ruvis_gles::texture::D3d11Producer;
use std::os::windows::io::OwnedHandle;
static NEXT: AtomicU64 = AtomicU64::new(1);
/// A single render-thread texture attachment. Drop the producer host on detach.
pub struct TextureSurface {
    pub(super) id: u64,
    callback: Box<dyn FnMut(&mut TextureContext<'_>) + Send>,
    consumer: Consumer,
    generation: u64,
}
impl TextureSurface {
    /// Invoke the callback on every GPU render request, including undamaged frames.
    pub fn new(callback: impl FnMut(&mut TextureContext<'_>) + Send + 'static) -> Self {
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            callback: Box::new(callback),
            consumer: Consumer::new(0, 4),
            generation: 0,
        }
    }
}
/// Temporary access to the current generation on the rendering thread.
pub struct TextureContext<'a> {
    access: Access<'a>,
    consumer: &'a mut Consumer,
    visible: bool,
    size: Option<[u32; 2]>,
    copied: bool,
}
impl TextureContext<'_> {
    /// Actual hardware adapter LUID.
    pub fn device(&self) -> u64 {
        self.access.device()
    }
    /// New registration epoch after remount or device recreation.
    pub fn generation(&self) -> u64 {
        self.access.generation()
    }
    /// Whether this frame can contribute to the scene.
    pub fn visible(&self) -> bool {
        self.visible
    }
    /// Import an owned NT handle. All slots must match the first slot's size.
    pub fn register(
        &mut self,
        slot: u8,
        handle: OwnedHandle,
        size: [u32; 2],
    ) -> Result<(), String> {
        self.access.register(slot, handle, size)?;
        self.size = Some(size);
        Ok(())
    }
    /// Accept a registered lease for copying or recycling.
    pub fn accept(&mut self, frame: Frame, copy: bool) -> Result<(), Reject> {
        if frame.generation != self.generation() {
            return Err(Reject::Stale);
        }
        if !self.access.registered(frame.slot) {
            return Err(Reject::InvalidSlot);
        }
        self.consumer.accept(frame, copy && self.visible)
    }
    /// Suppress a pending copy without dropping synchronization.
    pub fn supersede(&mut self, frame: Frame) -> bool {
        self.consumer.supersede(frame)
    }
    /// Attempt each lease once. Schedule another redraw when true.
    pub fn poll(&mut self, mut finish: impl FnMut(Frame, Outcome)) -> bool {
        if !self.visible {
            self.consumer.supersede_all();
        }
        let mut backend = Backend {
            access: &mut self.access,
            copied: false,
        };
        self.consumer.poll(&mut backend, |f, o| {
            self.copied |= o == Outcome::Copied;
            finish(f, o);
        })
    }
}
struct Backend<'a, 'b> {
    access: &'a mut Access<'b>,
    copied: bool,
}
impl SyncBackend for Backend<'_, '_> {
    fn try_acquire(&mut self, f: Frame) -> Acquire {
        self.copied = false;
        match self.access.try_acquire(f.slot) {
            Ok(true) => Acquire::Ready,
            Ok(false) => Acquire::Pending,
            Err(_) => Acquire::Failed,
        }
    }
    fn copy_and_flush(&mut self, f: Frame) -> bool {
        self.copied = self.access.copy(f.slot);
        self.copied
    }
    fn release(&mut self, f: Frame) -> bool {
        self.access.release(f.slot, self.copied)
    }
}
impl Scene {
    /// Attach a composited D3D11 source. Desktop hosts must explicitly enable ANGLE.
    pub fn set_surface_texture(
        &mut self,
        h: Handle,
        surface: Option<TextureSurface>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if let Some(t) = surface {
            if h.1 == self.root || self.nodes[&h.1].editor.is_some() || self.nodes[&h.1].native {
                return Err(Error::Invalid);
            }
            self.set_surface_bitmap(h, None)?;
            self.surfaces.remove(&h);
            self.textures.insert(h, t);
        } else if self.textures.remove(&h).is_none() {
            return Ok(());
        }
        self.nodes.get_mut(&h.1).unwrap().texture_size = None;
        self.layout.mark_dirty(h.1).unwrap();
        self.invalidate_style(h);
        Ok(())
    }
    pub(super) fn sync_textures(&mut self, driver: &mut ruvis_gles::Driver) -> Result<(), String> {
        driver.retain_streams(|id| self.textures.values().any(|t| t.id == id));
        if self.textures.is_empty() {
            return Ok(());
        }
        self.resolve_layout(&mut Stats::default())
            .map_err(|_| "Texture layout failed")?;
        for h in self.textures.keys().copied().collect::<Vec<_>>() {
            let visible = self.surface_layout(h).is_some_and(|l| l.visible)
                || (self.nodes[&h.1].natural_surface_size().is_none()
                    && self.nodes[&h.1].layout_bounds[2..].contains(&0.)
                    && !self.hidden(h));
            let t = self.textures.get_mut(&h).unwrap();
            let access = driver.stream(t.id)?;
            if self.angle_adapter.is_some_and(|a| a != access.device()) {
                return Err("ANGLE adapter mismatch".into());
            }
            if t.generation != access.generation() {
                t.generation = access.generation();
                t.consumer = Consumer::new(t.generation, 4);
            }
            let mut ctx = TextureContext {
                access,
                consumer: &mut t.consumer,
                visible,
                size: None,
                copied: false,
            };
            (t.callback)(&mut ctx);
            let copied = ctx.copied;
            if let Some(size) = ctx.size {
                let n = self.nodes.get_mut(&h.1).unwrap();
                n.texture_size = Some(size.map(|x| x as f32));
                self.layout.mark_dirty(h.1).unwrap();
                self.invalidate_style(h);
            }
            if copied && let Some(draw) = self.nodes[&h.1].draw {
                self.damage.invalidate(draw.clip);
            }
        }
        Ok(())
    }
}
