use super::*;
use tiny_skia::{Point, Transform};

/// Client-relative logical rectangles in [x, y, width, height] order.
/// A present rectangle with a zero dimension represents edge contact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntersectionGeometry {
    /// Transformed axis-aligned border box.
    pub target_rect: [f32; 4],
    /// Viewport or explicit root before margin.
    pub root_rect: [f32; 4],
    /// Root after applying margins. Inverted axes collapse to zero.
    pub root_bounds: [f32; 4],
    /// Target after intermediate clips only.
    pub clipped_rect: Option<[f32; 4]>,
    /// Final overlap, absent for separation or an inverted root.
    pub intersection_rect: Option<[f32; 4]>,
}

#[derive(Clone, Copy)]
struct Edges(f32, f32, f32, f32);
impl Edges {
    fn mapped(self, m: Transform) -> Self {
        let Self(l, t, r, b) = self;
        let mut pts = [
            Point::from_xy(l, t),
            Point::from_xy(r, t),
            Point::from_xy(l, b),
            Point::from_xy(r, b),
        ];
        m.map_points(&mut pts);
        let mut out = Self(pts[0].x, pts[0].y, pts[0].x, pts[0].y);
        for p in &pts[1..] {
            out.0 = out.0.min(p.x);
            out.1 = out.1.min(p.y);
            out.2 = out.2.max(p.x);
            out.3 = out.3.max(p.y);
        }
        out
    }
    fn rect(self) -> [f32; 4] {
        [
            self.0,
            self.1,
            (self.2 - self.0).max(0.),
            (self.3 - self.1).max(0.),
        ]
    }
    fn clip(self, other: Self) -> Option<Self> {
        let v = Self(
            self.0.max(other.0),
            self.1.max(other.1),
            self.2.min(other.2),
            self.3.min(other.3),
        );
        (v.0 <= v.2 && v.1 <= v.3).then_some(v)
    }
}

impl Scene {
    /// Query after layout. Margins are logical pixels in top/right/bottom/left order.
    /// None means pending layout, a hidden subtree, or no strict ancestor relationship.
    /// Uses transformed AABBs, without sibling occlusion, masks or rounded corners.
    pub fn intersection_geometry(
        &self,
        target: Handle,
        root: Option<Handle>,
        margin: [f32; 4],
    ) -> Result<Option<IntersectionGeometry>, Error> {
        self.check(target)?;
        if let Some(h) = root {
            self.check(h)?;
        }
        if !margin.iter().all(|v| v.is_finite()) {
            return Err(Error::Invalid);
        }
        if self.dirty || root == Some(target) {
            return Ok(None);
        }
        let mut root_box = root.is_none().then_some(Edges(
            0.,
            0.,
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        ));

        let mut limit = Some(Edges(
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::INFINITY,
        ));
        let Some(path) = self.geometry_path(target) else {
            return Ok(None);
        };
        for (h, world, w, height) in path {
            let key = h.1;
            let n = &self.nodes[&key];
            let l = self.layout.layout(key).unwrap();
            let border = Edges(0., 0., w, height).mapped(world);
            if h == target {
                let Some(raw) = root_box else { return Ok(None) };
                let [t, r, b, l] = margin;
                let expanded = Edges(raw.0 - l, raw.1 - t, raw.2 + r, raw.3 + b);
                let clipped = limit.and_then(|c| c.clip(border));
                return Ok(Some(IntersectionGeometry {
                    target_rect: border.rect(),
                    root_rect: raw.rect(),
                    root_bounds: expanded.rect(),
                    clipped_rect: clipped.map(Edges::rect),
                    intersection_rect: clipped.and_then(|c| c.clip(expanded)).map(Edges::rect),
                }));
            }
            let b = l.border;
            let gutter = l.scrollbar_size;
            let padding = Edges(
                b.left,
                b.top,
                (w - b.right - gutter.width).max(b.left),
                (height - b.bottom - gutter.height).max(b.top),
            )
            .mapped(world);
            let visible = if n.clip_children || n.clip_radius > 0. {
                [false; 2]
            } else {
                n.visible_axes
            };
            let scroll = self.scrolls.contains_key(&h);
            if Some(h) == root {
                root_box = Some(if key != self.root && (scroll || visible != [true, true]) {
                    padding
                } else {
                    border
                });
            } else if root_box.is_some() && key != self.root && visible != [true, true] {
                let mut clip = if scroll
                    || visible != [false, false]
                    || gutter.width > 0.
                    || gutter.height > 0.
                    || self.layout.style(key).unwrap().overflow != taffy::Point::default()
                {
                    padding
                } else {
                    border
                };
                if visible[0] {
                    clip.0 = f32::NEG_INFINITY;
                    clip.2 = f32::INFINITY;
                }
                if visible[1] {
                    clip.1 = f32::NEG_INFINITY;
                    clip.3 = f32::INFINITY;
                }
                limit = limit.and_then(|c| c.clip(clip));
            }
        }
        Ok(None)
    }

    /// Map physical client coordinates to logical coordinates relative to the
    /// target's padding edge. Uses the last layout and current transforms and
    /// scroll offsets, independent of clipping, hit testing and pointer capture.
    pub fn padding_point(&self, target: Handle, physical: [f64; 2]) -> Option<[f64; 2]> {
        self.check(target).ok()?;
        let (_, m, _, _) = self.geometry_path(target)?.last()?;
        let b = self.layout.layout(target.1).ok()?.border;
        let [sx, sy, kx, ky, tx, ty] = [m.sx, m.sy, m.kx, m.ky, m.tx, m.ty].map(f64::from);
        let det = sx * sy - kx * ky;
        if det == 0. || !det.is_finite() {
            return None;
        }
        let [px, py] = physical.map(|v| v / f64::from(self.scale));
        let (x, y) = (px - tx, py - ty);
        let point = [
            (sy * x - kx * y) / det - f64::from(b.left),
            (sx * y - ky * x) / det - f64::from(b.top),
        ];
        point.iter().all(|v| v.is_finite()).then_some(point)
    }

    fn geometry_path(
        &self,
        target: Handle,
    ) -> Option<impl Iterator<Item = (Handle, Transform, f32, f32)> + '_> {
        let mut path = Vec::new();
        let mut id = Some(target.1);
        while let Some(k) = id {
            if !self.nodes[&k].has_layout_box {
                return None;
            }
            path.push(k);
            id = if self.top_layers.contains(&Handle(self.id, k)) {
                None
            } else {
                self.layout.parent(k)
            };
        }
        // Replay only the ancestor chain. A culled branch can retain stale Draw
        // coordinates even though its layout and scroll offsets are current.
        Some(
            path.into_iter()
                .rev()
                .scan(Transform::identity(), move |world, key| {
                    let h = Handle(self.id, key);
                    let n = &self.nodes[&key];
                    let l = self.layout.layout(key).unwrap();
                    let overlay = self.popup.iter().chain(&self.hint).any(|p| p.root == h);
                    let [x, y, w, height] = if overlay || n.grid_box.is_some() {
                        n.layout_bounds
                    } else {
                        [l.location.x, l.location.y, l.size.width, l.size.height]
                    };
                    let base = n
                        .matrix
                        .unwrap_or_else(|| n.affine.logical_matrix([0., 0., w, height], 1.));
                    let local = self.motions.geometry(h).map_or(base, |g| {
                        let size = Size { width: w, height };
                        motion::compose(
                            motion::local_matrix(g, size, 1.),
                            g,
                            size,
                            1.,
                            [0., 0.],
                            base,
                        )
                    });
                    *world = world
                        .pre_translate(x + n.translate_fraction * w, y)
                        .pre_concat(local);
                    let current = *world;
                    if !self.grids.contains_key(&h) {
                        let dx = self.horizontal_range(h).map_or(0., |r| r.0 as f32);
                        let dy = if self.rows.contains_key(&h) {
                            0.
                        } else {
                            self.scrolls.get(&h).map_or(0., scroll::Scroll::translation)
                        };
                        *world = world.pre_translate(-dx, -dy);
                    }
                    Some((h, current, w, height))
                }),
        )
    }
}
