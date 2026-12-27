//! Local premultiplied surfaces for animated field-only groups.
//! Rasterize before applying each transform. Sampling a discontinuous field
//! directly in world space loses the coverage of its rotating texel edges.
use super::*;
type Color = [f32; 4];
fn over(a: Color, b: Color) -> Color {
    std::array::from_fn(|i| a[i] + b[i] * (1. - a[3]))
}
fn ink(c: Ink, accent: u32) -> Color {
    let a = paint::alpha(c) as f32 / 255.;
    let [_, r, g, b] = paint::solid(c, accent).to_be_bytes();
    [
        r as f32 * a / 255.,
        g as f32 * a / 255.,
        b as f32 * a / 255.,
        a,
    ]
}
struct Surface {
    origin: [i32; 2],
    w: usize,
    h: usize,
    data: Vec<Color>,
    inverse: Transform,
}
impl Surface {
    fn sample(&self, mut p: sk::Point) -> Color {
        self.inverse.map_point(&mut p);
        let x = p.x - self.origin[0] as f32 - 0.5;
        let y = p.y - self.origin[1] as f32 - 0.5;
        let (i, j) = (x.floor() as i64, y.floor() as i64);
        let mut out = [0.; 4];
        for v in [j, j.saturating_add(1)] {
            for u in [i, i.saturating_add(1)] {
                if (u as usize) < self.w && (v as usize) < self.h {
                    let weight = (1. - (x - u as f32).abs()) * (1. - (y - v as f32).abs());
                    for (c, s) in out
                        .iter_mut()
                        .zip(self.data[v as usize * self.w + u as usize])
                    {
                        *c += s * weight;
                    }
                }
            }
        }
        out
    }
}
impl Scene {
    fn field_surface(
        &self,
        cmds: &[Draw],
        i: usize,
        depth: u8,
        remaining: &mut usize,
    ) -> Option<Surface> {
        let h = cmds[i].node;
        let n = &self.nodes[&h.1];
        if depth >= 4
            || !n.visible
            || !self.has_field_viewport(h)
            || self.relative.contains_key(&h)
            || self.relative_masks.contains_key(&h)
            || self.polygons.contains_key(&h)
            || self.mask_stacks.contains_key(&h)
            || n.gradient.is_some()
            || n.radial_mask.is_some()
            || n.clip_children
            || n.clip_ratio.is_some()
            || n.clip_radius != 0.
            || n.paint_shift != 0.
            || n.decoration != Decoration::default()
            || n.outer_outline.is_some()
            || n.inset_outline.is_some()
            || !n.shadows.is_empty()
            || !n.inset_shadows.is_empty()
            || n.native
            || self.focused() == Some(h)
        {
            return None;
        }
        let base = match n.visual {
            Visual::Empty => [0.; 4],
            Visual::Panel(color, 0.) => ink(color, self.accent),
            _ => return None,
        };
        let style = self.effects.get(&h);
        if style.is_some_and(|s| {
            s.blend != BlendMode::SourceOver || !s.filters.is_empty() || s.backdrop_blur != 0.
        }) {
            return None;
        }
        let precise = self.precise.get(&h);
        let [x, y, r, b] = n.local?.edges();
        let (width, height) = (r.abs_diff(x) as usize, b.abs_diff(y) as usize);
        let len = width.checked_mul(height)?;
        *remaining = remaining.checked_sub(len)?;
        // Unmasked overflow may extend beyond the local allocation.
        if n.end > i + 1
            && style.is_none_or(|v| v.mask.is_none())
            && precise.is_none_or(|v| v.mask.is_none())
        {
            return None;
        }
        // Bound both storage and parent-pixel x child sampling work.
        let mut work = 1_048_576usize;
        let mut children = vec![];
        let mut j = i + 1;
        while j < n.end.min(cmds.len()) {
            work = work.checked_sub(len)?;
            let child = &self.nodes[&cmds[j].node.1];
            if self.layout.parent(cmds[j].node.1) != Some(h.1) || child.end <= j {
                return None;
            }
            children.push(self.field_surface(cmds, j, depth + 1, remaining)?);
            j = child.end;
        }
        let mut data = Vec::with_capacity(len);
        let size = [width as f32, height as f32];
        for v in 0..height {
            for u in 0..width {
                let (a, b) = ((u as f32 + 0.5) / size[0], (v as f32 + 0.5) / size[1]);
                let mut c = [0.; 4];
                if let Some(s) = style {
                    for fill in &s.backgrounds {
                        c = over(ink(fill.sample(a, b, self.accent), self.accent), c);
                    }
                }
                if let Some(s) = precise {
                    for fill in &s.backgrounds {
                        c = over(local_sample(fill, a, b, size), c);
                    }
                }
                c = over(base, c);
                if !children.is_empty() {
                    let mut p =
                        sk::Point::from_xy(x as f32 + u as f32 + 0.5, y as f32 + v as f32 + 0.5);
                    n.world.map_point(&mut p);
                    for child in &children {
                        c = over(child.sample(p), c);
                    }
                }
                let mut alpha = n.opacity;
                if let Some(m) = style.and_then(|s| s.mask.as_ref()) {
                    alpha *= paint::alpha(m.sample(a, b, self.accent)) as f32 / 255.;
                }
                if let Some(m) = precise.and_then(|s| s.mask.as_ref()) {
                    alpha *= local_sample(m, a, b, size)[3];
                }
                data.push(c.map(|v| v * alpha));
            }
        }
        Some(Surface {
            origin: [x, y],
            w: width,
            h: height,
            data,
            inverse: n.inverse,
        })
    }
    pub(super) fn paint_field_surface(
        &mut self,
        cmds: &[Draw],
        i: usize,
        area: Rect,
        stats: &mut Stats,
        depth: u8,
    ) -> bool {
        let limit = 1_048_576;
        let mut remaining = limit;
        let Some(rect) = area.intersection(cmds[i].clip) else {
            return false;
        };
        let Some(layer) = self.field_surface(cmds, i, depth, &mut remaining) else {
            return false;
        };
        let [l, t, r, b] = rect.edges();
        for y in t..b {
            for x in l..r {
                let c = layer.sample(sk::Point::from_xy(x as f32 + 0.5, y as f32 + 0.5));
                let dst = &mut self.pixels[y as usize * self.width as usize + x as usize];
                let [r, g, b, _] =
                    over(c, ink(Ink::Rgb(*dst), self.accent)).map(|v| (v * 255.).round() as u8);
                *dst = u32::from_be_bytes([0, r, g, b]);
            }
        }
        stats.composition_bytes = stats
            .composition_bytes
            .max((limit - remaining) * size_of::<Color>());
        stats.painted += cmds.len() - i;
        true
    }
}

fn local_sample(fill: &PreciseFill, u: f32, v: f32, size: [f32; 2]) -> Color {
    // Evaluate sweep texels in physical coordinates. At a shared ray
    // the ending segment owns its last sample before interpolation.
    if let Field::Conic { center, turns } = fill.field
        && !fill.repeat
    {
        let x = u * size[0] - center[0] * size[0];
        let y = v * size[1] - center[1] * size[1];
        let t = (y.atan2(x) / std::f32::consts::TAU - turns).rem_euclid(1.);
        let i = fill.stops.partition_point(|(p, _)| *p < t);
        if i + 1 < fill.stops.len() && fill.stops[i].0 == t && fill.stops[i + 1].0 == t {
            let [r, g, b, a] = fill.stops[i].1;
            return [r * a, g * a, b * a, a];
        }
        return fill.sample_at(t);
    }
    fill.sample(u, v, size)
}
