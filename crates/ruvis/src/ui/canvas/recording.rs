use super::super::primitives::Packet;
use super::*;
use std::borrow::Cow;
/// Representation delivered to the scene, before renderer selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasSubmission {
    /// Ordered path operations. A software scene can replay them too.
    Paths(usize),
    /// A software image is required for this frame.
    Bitmap,
}
#[derive(Default)]
pub(super) struct Recording {
    packet: Packet,
    raster: bool,
    // Reuse immutable edges across frame resets. Bound both packet and cache.
    cache: Vec<Vector>,
    edges: usize,
}
impl Canvas2D {
    /// Start transparent and record compatible commands until an operation
    /// needs destination pixels. A reset or complete clear resumes recording.
    pub fn recording(width: u32, height: u32) -> Result<Self, Error> {
        let mut c = Self::new(width, height)?;
        c.recording = Some(Recording::default());
        Ok(c)
    }
    /// Update an explicitly sized scene leaf. Use backing size / scene scale
    /// for its logical dimensions. No renderer calls or GPU readbacks are made.
    pub fn sync(&self, scene: &mut Scene, node: Handle) -> Result<CanvasSubmission, Error> {
        scene.check(node)?;
        let (visual, kind) = if let Some(r) = &self.recording
            && !r.raster
        {
            let k = 1. / scene.scale;
            let parts = r
                .packet
                .0
                .iter()
                .map(|(v, m)| (v.clone(), m.post_scale(k, k)))
                .collect();
            (
                Packet(parts).visual(),
                CanvasSubmission::Paths(r.packet.0.len()),
            )
        } else {
            (Visual::Picture(self.snapshot()), CanvasSubmission::Bitmap)
        };
        scene.apply(std::vec![Change::Visual(node, visual)])?;
        Ok(kind)
    }
    pub(super) fn read_pixels(&self) -> Cow<'_, Pixmap> {
        if let Some(r) = &self.recording
            && !r.raster
        {
            let mut dst = self.pixels.clone();
            r.packet.paint(&mut dst, self.state.accent);
            Cow::Owned(dst)
        } else {
            Cow::Borrowed(&self.pixels)
        }
    }
    pub(super) fn materialize(&mut self) {
        if let Some(r) = &mut self.recording
            && !r.raster
        {
            r.packet.paint(&mut self.pixels, self.state.accent);
            r.packet.0.clear();
            r.raster = true;
        }
    }
    pub(super) fn clear_storage(&mut self) {
        if let Some(r) = &mut self.recording {
            r.packet.0.clear();
            r.edges = 0;
            if !r.raster {
                return;
            }
            r.raster = false;
        }
        self.pixels.data_mut().fill(0)
    }
    pub(super) fn record_path(&mut self, path: &Path, rule: FillRule, color: Rgba) -> bool {
        let Some(r) = &mut self.recording else {
            return false;
        };
        if r.raster || r.packet.0.len() >= 4096 {
            return false;
        }
        let ink = Ink::Rgba(u32::from_be_bytes(color));
        let index = r.packet.0.len();
        let v = if let Some(v) = r.cache.get(index)
            && {
                let s = &v.shapes()[0];
                s.ink == ink && s.rule == rule && s.path == *path
            } {
            v.clone()
        } else {
            let Ok(v) = Vector::path(path.clone(), Some((ink, rule)), None) else {
                return false;
            };
            if index < 128 && path.len() <= 256 {
                if index < r.cache.len() {
                    r.cache[index] = v.clone()
                } else if r.cache.len() == index {
                    r.cache.push(v.clone())
                }
            }
            v
        };
        r.edges += v.shapes()[0].edges.len();
        if r.edges > 65536 {
            return false;
        }
        r.packet.0.push((v, Matrix::identity()));
        true
    }
}
