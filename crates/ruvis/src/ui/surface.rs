//! External presentation attached to the layout of a scene node.
use super::*;
use std::sync::{RwLock, atomic::AtomicBool};

/// A coherent logical snapshot. Rectangles are [left, top, width, height].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceLayout {
    /// Content box excluding padding and borders, in host coordinates.
    pub content: [f32; 4],
    /// Unclipped destination of the source.
    pub fitted: [f32; 4],
    /// Visible part of the fitted rectangle.
    pub clip: [f32; 4],
    /// Physical pixels per logical unit.
    pub scale: f32,
    /// True when the surface has visible pixels.
    pub visible: bool,
    /// Source units, defaulting to the logical content extent.
    pub intrinsic: [f32; 2],
    /// Original geometry for inverse mapping of transformed frames.
    pub mapping: Option<SurfaceMapping>,
}
/// Local frame geometry and its physical scene transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMapping {
    world: Transform,
    fitted: [f32; 4],
    content: [f32; 4],
}
fn project(m: Transform, scale: f32, [x, y]: [f32; 2]) -> [f32; 2] {
    let mut p = resvg::tiny_skia::Point::from_xy(x * scale, y * scale);
    m.map_point(&mut p);
    [p.x / scale, p.y / scale]
}
fn contains([x, y, w, h]: [f32; 4], [a, b]: [f32; 2]) -> bool {
    (x..x + w).contains(&a) && (y..y + h).contains(&b)
}
impl SurfaceLayout {
    /// Map a visible host point to the source. Excludes letterboxing and clipped areas.
    pub fn host_to_source(self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        if !self.visible || !contains(self.clip, [x, y]) {
            return None;
        }
        let (fit, [x, y]) = if let Some(m) = self.mapping {
            let p = project(m.world.invert()?, self.scale, [x, y]);
            if !contains(m.content, p) || !contains(m.fitted, p) {
                return None;
            }
            (m.fitted, p)
        } else {
            (self.fitted, [x, y])
        };
        let [a, b, u, v] = fit;
        Some([
            (x - a) / u * self.intrinsic[0],
            (y - b) / v * self.intrinsic[1],
        ])
    }
    /// Map a source point to the host if the resulting point is visible.
    pub fn source_to_host(self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let [a, b, u, v] = self.mapping.map_or(self.fitted, |m| m.fitted);
        let p = [a + x / self.intrinsic[0] * u, b + y / self.intrinsic[1] * v];
        let p = self.mapping.map_or(p, |m| project(m.world, self.scale, p));
        self.host_to_source(p).map(|_| p)
    }
    /// Physical destination in host client pixels, rounded at both edges.
    pub fn pixels(self) -> [i32; 4] {
        let [l, t, r, b] = self.edges(self.fitted);
        [l, t, r.saturating_sub(l), b.saturating_sub(t)]
    }
    fn edges(self, [x, y, w, h]: [f32; 4]) -> [i32; 4] {
        [x, y, x + w, y + h].map(|v| (v * self.scale).round() as i32)
    }
    /// Visible rectangle relative to the destination, in physical pixels.
    pub fn local_clip(self) -> [i32; 4] {
        let [x, y, w, h] = self.pixels();
        let [l, t, r, b] = self.edges(self.clip);
        let l = l.saturating_sub(x).clamp(0, w.max(0));
        let t = t.saturating_sub(y).clamp(0, h.max(0));
        [
            l,
            t,
            (r.saturating_sub(x).min(w) - l).max(0),
            (b.saturating_sub(y).min(h) - t).max(0),
        ]
    }
}

/// A cross-thread view of a host-owned presentation window. Clones do not own the HWND.
#[derive(Clone)]
pub struct SurfaceTarget {
    pub(crate) child: isize,
    pub(crate) parent: isize,
    pub(crate) shared: Arc<Shared>,
}
pub(crate) struct Shared {
    pub(crate) layout: RwLock<SurfaceLayout>,
    pub(crate) alive: AtomicBool,
}
impl SurfaceTarget {
    /// Child window for an external presenter. Stop using it on detach.
    pub fn hwnd(&self) -> isize {
        self.child
    }
    /// The actual parent supplied by the desktop host.
    pub fn parent_hwnd(&self) -> isize {
        self.parent
    }
    /// Read the latest coherent geometry without accessing the scene.
    pub fn layout(&self) -> SurfaceLayout {
        *self.shared.layout.read().unwrap_or_else(|e| e.into_inner())
    }
    /// False once detach begins. A retained identifier is not a lifetime guarantee.
    pub fn is_alive(&self) -> bool {
        self.shared.alive.load(Ordering::Acquire)
    }
}
pub(crate) type Callback = Arc<std::sync::Mutex<Box<dyn FnMut(Option<SurfaceTarget>) + Send>>>;
/// Registration for a desktop presentation target.
pub struct Surface {
    #[cfg_attr(not(all(windows, feature = "desktop-svg")), allow(dead_code))]
    pub(crate) callback: Callback,
}
impl Surface {
    /// Called on a worker with Some on mount and None on detach.
    /// Return promptly after mount and release all presentation resources before returning from detach.
    pub fn new(f: impl FnMut(Option<SurfaceTarget>) + Send + 'static) -> Self {
        Self {
            callback: Arc::new(std::sync::Mutex::new(Box::new(f))),
        }
    }
}
fn intersect([x, y, w, h]: [f32; 4], [a, b, u, v]: [f32; 4]) -> [f32; 4] {
    let (l, t) = (x.max(a), y.max(b));
    [
        l,
        t,
        ((x + w).min(a + u) - l).max(0.),
        ((y + h).min(b + v) - t).max(0.),
    ]
}
impl Scene {
    /// Attach or detach an external renderer. Headless scenes only compute geometry.
    pub fn set_surface(&mut self, h: Handle, surface: Option<Surface>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(surface) = surface {
            #[cfg(all(feature = "texture-d3d11", windows))]
            self.set_surface_texture(h, None)?;
            self.set_surface_bitmap(h, None)?;
            self.surfaces.insert(h, surface);
        } else {
            self.surfaces.remove(&h);
        }
        self.invalidate_style(h);
        Ok(())
    }
    /// Set natural dimensions for measurement and coordinate conversion.
    pub fn set_surface_intrinsic(
        &mut self,
        h: Handle,
        size: Option<[f32; 2]>,
    ) -> Result<(), Error> {
        self.check(h)?;
        if size.is_some_and(|v| v.iter().any(|x| !x.is_finite() || *x <= 0.)) {
            return Err(Error::Invalid);
        }
        let node = self.nodes.get_mut(&h.1).unwrap();
        if node.surface_size != size {
            node.surface_size = size;
            self.layout.mark_dirty(h.1).unwrap();
            self.invalidate_style(h);
        }
        Ok(())
    }
    /// Last resolved logical geometry, including a hidden snapshot for a mounted but clipped node.
    pub fn surface_layout(&self, h: Handle) -> Option<SurfaceLayout> {
        self.check(h).ok()?;
        let node = &self.nodes[&h.1];
        let composited = node.surface_base.is_some();
        #[cfg(all(feature = "texture-d3d11", windows))]
        let composited = composited || self.textures.contains_key(&h);
        let size = node
            .natural_surface_size()
            .or_else(|| node.frame().map(Image::intrinsic_size));
        if !composited && !self.surfaces.contains_key(&h) && size.is_none() {
            return None;
        }
        let mut output = SurfaceLayout {
            scale: self.scale,
            intrinsic: size.unwrap_or_default(),
            ..Default::default()
        };
        if self.hidden(h) {
            return Some(output);
        }
        let [x, y, w, hgt] = node.layout_bounds;
        let l = self.layout.layout(h.1).ok()?;
        let inset = l.padding + l.border;
        let w = (w - inset.left - inset.right - l.scrollbar_size.width).max(0.);
        let hgt = (hgt - inset.top - inset.bottom - l.scrollbar_size.height).max(0.);
        let (x, y) = (x + inset.left, y + inset.top);
        output.content = [x, y, w, hgt];
        output.intrinsic = size.unwrap_or([w, hgt]);
        let [a, b] = output.intrinsic;
        if w <= 0. || hgt <= 0. || a <= 0. || b <= 0. {
            return Some(output);
        }
        let m = node.fit.mapping(w, hgt, [a, b], 1., node.image_position);
        output.fitted = [x + m.tx, y + m.ty, a * m.sx, b * m.sy];
        if composited && node.transformed {
            // SurfaceLayout describes rectangular extents. Preserve the host-space
            // bounding boxes even when the scene rotates a composited layer.
            let bounds = |[x, y, w, h]: [f32; 4]| {
                let mut l = f32::INFINITY;
                let mut t = l;
                let mut r = f32::NEG_INFINITY;
                let mut b = r;
                for (u, v) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                    let mut p = resvg::tiny_skia::Point::from_xy(u * self.scale, v * self.scale);
                    node.world.map_point(&mut p);
                    l = l.min(p.x);
                    t = t.min(p.y);
                    r = r.max(p.x);
                    b = b.max(p.y);
                }
                [l, t, r - l, b - t].map(|v| v / self.scale)
            };
            output.mapping = Some(SurfaceMapping {
                world: node.world,
                fitted: output.fitted,
                content: output.content,
            });
            output.content = bounds(output.content);
            output.fitted = bounds(output.fitted);
        }
        if !output.fitted.iter().all(|x| x.is_finite()) {
            return Some(output);
        }
        let Some(draw) = node.draw else {
            return Some(output);
        };
        let [left, top, right, bottom] = draw.clip.edges().map(|i| i as f32 / self.scale);
        output.clip = intersect(
            intersect(output.fitted, output.content),
            [left, top, right - left, bottom - top],
        );
        let mut id = Some(h.1);
        while let Some(key) = id {
            let n = &self.nodes[&key];
            if n.opacity == 0. || (!composited && (n.opacity < 1. || n.transformed)) {
                return Some(output);
            }
            id = self.layout.parent(key);
        }
        let [_, _, cw, ch] = output.local_clip();
        output.visible = cw > 0 && ch > 0;
        Some(output)
    }
}

/// Immutable, shared scene frame. Construction may run on a worker.
#[derive(Clone, PartialEq)]
pub struct SurfaceBitmap(Image);
impl SurfaceBitmap {
    fn validate(w: u32, h: u32, len: usize) -> Result<(), Error> {
        if w.checked_mul(h)
            .is_some_and(|n| (1..=32_000_000).contains(&n) && n as usize * 4 == len)
        {
            Ok(())
        } else {
            Err(Error::Image)
        }
    }
    /// Copy tightly packed straight RGBA8 rows after validating dimensions.
    pub fn from_rgba8(width: u32, height: u32, bytes: &[u8]) -> Result<Self, Error> {
        Self::validate(width, height, bytes.len())?;
        Self::rgba8(width, height, bytes.to_vec())
    }
    /// Premultiply an owned buffer in place. Maximum 32 million pixels.
    pub fn rgba8(width: u32, height: u32, mut bytes: Vec<u8>) -> Result<Self, Error> {
        Self::validate(width, height, bytes.len())?;
        for pixel in bytes.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            if alpha != 255 {
                for c in &mut pixel[..3] {
                    *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
                }
            }
        }
        let size = resvg::tiny_skia::IntSize::from_wh(width, height).ok_or(Error::Image)?;
        Ok(Self(Image(Arc::new(Source::Bitmap(
            Pixmap::from_vec(bytes, size).ok_or(Error::Image)?,
        )))))
    }
    /// Physical source dimensions.
    pub fn size(&self) -> [u32; 2] {
        self.0.intrinsic_size().map(|v| v as u32)
    }
}
impl Node {
    pub(super) fn natural_surface_size(&self) -> Option<[f32; 2]> {
        #[cfg(all(feature = "texture-d3d11", windows))]
        if self.surface_size.is_none() {
            return self.texture_size;
        }
        self.surface_size
    }

    fn frame(&self) -> Option<&Image> {
        self.surface_base.as_ref()?;
        match &self.visual {
            Visual::Picture(image) => Some(image),
            _ => None,
        }
    }
}
/// Last collected presentation conditions. Coverage is conservative.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceDiagnostics {
    /// Nonempty presentable region before testing later siblings.
    pub visible: bool,
    /// Part of the fitted image is clipped.
    pub clipped: bool,
    /// One opaque rectangular panel covers the visible region.
    pub occluded: bool,
    /// Potential intersection with later content.
    pub overlap: bool,
    /// A local or ancestor transform is active.
    pub transformed: bool,
    /// Local or ancestor opacity is below one.
    pub translucent: bool,
    /// Rounded clipping may affect presentation.
    pub rounded: bool,
}
impl Scene {
    /// Install a shared frame in place of a window binding. None restores the underlying visual.
    pub fn set_surface_bitmap(
        &mut self,
        h: Handle,
        frame: Option<SurfaceBitmap>,
    ) -> Result<(), Error> {
        self.check(h)?;
        #[cfg(all(feature = "texture-d3d11", windows))]
        if frame.is_some() {
            self.set_surface_texture(h, None)?;
        }
        let n = self.nodes.get_mut(&h.1).unwrap();
        if n.frame() == frame.as_ref().map(|v| &v.0) {
            return Ok(());
        }
        let old = n.frame().map(Image::intrinsic_size);
        if let Some(frame) = frame {
            if n.editor.is_some() || n.native {
                return Err(Error::Invalid);
            }
            self.surfaces.remove(&h);
            let previous = std::mem::replace(&mut n.visual, Visual::Picture(frame.0));
            if n.surface_base.is_none() {
                n.surface_base = Some(Box::new(previous));
            }
        } else if let Some(base) = n.surface_base.take() {
            n.visual = *base;
        }
        let new = n.frame().map(Image::intrinsic_size);
        if n.picture_style.is_some() || (new.is_none() && matches!(n.visual, Visual::Picture(_))) {
            let mut style = self.layout.style(h.1).unwrap().clone();
            n.refresh_picture_layout(&mut style);
            self.layout.set_style(h.1, style).unwrap();
        }
        if old.is_none() || new.is_none() || (n.surface_size.is_none() && old != new) {
            n.intrinsic = None;
            self.layout.mark_dirty(h.1).unwrap();
            self.invalidate_style(h);
        } else {
            n.clear_layer();
            if let Some(d) = n.draw {
                self.damage.invalidate(d.clip);
            }
        }
        Ok(())
    }
    fn presentation_flags(&self, h: Handle) -> SurfaceDiagnostics {
        let mut d = SurfaceDiagnostics::default();
        let mut id = Some(h.1);
        while let Some(key) = id {
            let n = &self.nodes[&key];
            d.transformed |= n.transformed;
            d.translucent |= n.opacity < 1.;
            d.rounded |= n.clip_radius > 0.
                || n.decoration.radii.iter().any(|r| *r > 0.)
                || matches!(n.visual,Visual::Panel(_,r) if r>0.);
            id = self.layout.parent(key);
        }
        d
    }
    /// Report geometric visibility and conservative paint order information after layout.
    pub fn surface_diagnostics(&self, h: Handle) -> Option<SurfaceDiagnostics> {
        let layout = self.surface_layout(h)?;
        let mut d = self.presentation_flags(h);
        d.visible = layout.visible;
        d.clipped = layout.clip != layout.fitted;
        if !layout.visible {
            return Some(d);
        }
        let [x, y, w, height] = layout.clip;
        let mut later = false;
        for draw in &self.list {
            if draw.node == h {
                later = true;
                continue;
            }
            let native = self.surfaces.contains_key(&draw.node);
            if !later && !native {
                continue;
            }
            let n = &self.nodes[&draw.node.1];
            if n.opacity == 0.
                || (!native && matches!(n.visual, Visual::Empty) && n.editor.is_none() && !n.native)
            {
                continue;
            }
            let [l, t, r, b] = draw.clip.edges().map(|v| v as f32 / self.scale);
            if l >= x + w || t >= y + height || r <= x || b <= y {
                continue;
            }
            d.overlap = true;
            if !d.transformed
                && l <= x
                && t <= y
                && r >= x + w
                && b >= y + height
                && matches!(n.visual,Visual::Panel(ink,0.) if paint::alpha(ink)==255)
                && n.gradient.is_none()
                && n.border_colors.is_none()
                && n.decoration.border.is_none()
                && !n.native
            {
                let flags = self.presentation_flags(draw.node);
                if !flags.rounded && !flags.translucent && !flags.transformed {
                    d.occluded = true;
                    break;
                }
            }
        }
        Some(d)
    }
}
