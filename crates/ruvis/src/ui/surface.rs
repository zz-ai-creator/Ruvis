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
}
impl SurfaceLayout {
    /// Map a visible host point to the source. Excludes letterboxing and clipped areas.
    pub fn host_to_source(self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let [l, t, w, h] = self.clip;
        let [a, b, u, v] = self.fitted;
        (self.visible && (l..l + w).contains(&x) && (t..t + h).contains(&y)).then(|| {
            [
                (x - a) / u * self.intrinsic[0],
                (y - b) / v * self.intrinsic[1],
            ]
        })
    }
    /// Map a source point to the host if the resulting point is visible.
    pub fn source_to_host(self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let [a, b, u, v] = self.fitted;
        let p = [a + x / self.intrinsic[0] * u, b + y / self.intrinsic[1] * v];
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
    #[cfg_attr(not(all(windows, feature = "desktop")), allow(dead_code))]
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
        if !self.surfaces.contains_key(&h) && node.surface_size.is_none() {
            return None;
        }
        let mut output = SurfaceLayout {
            scale: self.scale,
            intrinsic: node.surface_size.unwrap_or_default(),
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
        output.intrinsic = node.surface_size.unwrap_or([w, hgt]);
        let [a, b] = output.intrinsic;
        if w <= 0. || hgt <= 0. || a <= 0. || b <= 0. {
            return Some(output);
        }
        let m = node.fit.mapping(w, hgt, [a, b], 1., node.image_position);
        output.fitted = [x + m.tx, y + m.ty, a * m.sx, b * m.sy];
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
            if n.opacity < 1. || n.transformed {
                return Some(output);
            }
            id = self.layout.parent(key);
        }
        let [_, _, cw, ch] = output.local_clip();
        output.visible = cw > 0 && ch > 0;
        Some(output)
    }
}
