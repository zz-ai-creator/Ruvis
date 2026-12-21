use super::*;
use tiny_skia as sk;

/// Layer coordinate space is the physical axis-aligned border box, normalized to `[0, 1]`.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    /// Uniform color.
    Solid(Ink),

    /// Linear ramp.
    Linear {
        /// Start point.
        start: [f32; 2],
        /// End point.
        end: [f32; 2],
    },

    /// Elliptical distance ramp.
    Radial {
        /// Center in normalized coordinates.
        center: [f32; 2],
        /// Positive horizontal and vertical radii.
        radii: [f32; 2],
    },
    /// Clockwise turns measured from the positive x axis.
    Conic {
        /// Center in normalized coordinates.
        center: [f32; 2],
        /// Starting angle in turns.
        turns: f32,
    },
}
/// Premultiplied color stops. Solid fields ignore stops.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerFill {
    /// Spatial parameterization.
    pub field: Field,

    /// Ascending positions in the unit interval.
    pub stops: Vec<(f32, Ink)>,
}
impl LayerFill {
    fn valid(&self) -> bool {
        let finite = |p: [f32; 2]| p.into_iter().all(f32::is_finite);
        let geometry = match self.field {
            Field::Solid(_) => return true,
            Field::Linear { start, end } => finite(start) && finite(end) && start != end,
            Field::Radial { center, radii } => {
                finite(center) && finite(radii) && radii.iter().all(|&r| r > 0.)
            }
            Field::Conic { center, turns } => finite(center) && turns.is_finite(),
        };
        geometry
            && (2..=256).contains(&self.stops.len())
            && self.stops.iter().all(|k| (0.0..=1.).contains(&k.0))
            && self.stops.windows(2).all(|w| w[0].0 < w[1].0)
    }
    fn sample(&self, x: f32, y: f32, accent: u32) -> Ink {
        let t = match self.field {
            Field::Solid(c) => return c,
            Field::Linear {
                start: [a, b],
                end: [c, d],
            } => {
                let (dx, dy) = (c - a, d - b);
                ((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)
            }
            Field::Radial {
                center: [a, b],
                radii: [rx, ry],
            } => ((x - a) / rx).hypot((y - b) / ry),
            Field::Conic {
                center: [a, b],
                turns,
            } => ((y - b).atan2(x - a) / core::f32::consts::TAU - turns).rem_euclid(1.),
        };
        let i = self.stops.partition_point(|s| s.0 <= t);
        if i == 0 {
            return self.stops[0].1;
        }
        let (l, a) = self.stops[i - 1];
        let Some(&(r, b)) = self.stops.get(i) else {
            return a;
        };
        paint::mix_ink(a, b, (t - l) / (r - l), accent)
    }
}
/// Software group compositing. Backgrounds are listed bottom to top beneath the visual.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerStyle {
    /// Bottom layer first.
    pub backgrounds: Vec<LayerFill>,

    /// Final alpha field.
    pub mask: Option<LayerFill>,

    /// Ordered subtree effects.
    pub filters: Vec<Effect>,

    /// Blur radius in logical pixels.
    pub backdrop_blur: f32,
    /// Blend against the destination.
    pub blend: BlendMode,
}
impl Default for LayerStyle {
    fn default() -> Self {
        Self {
            backgrounds: Vec::new(),
            mask: None,
            filters: Vec::new(),
            backdrop_blur: 0.,
            blend: BlendMode::SourceOver,
        }
    }
}
impl Scene {
    pub(super) fn invalidate_layers(&mut self) {
        if let Some(r) = Rect::new(0, 0, self.width as i32, self.height as i32) {
            self.damage.invalidate(r);
        }
    }
    /// Apply a clipped software layer. Clearing releases its style. Explicit GPU requests
    /// reject this operation rather than silently counting a software render as GPU.
    pub fn set_layer_style(&mut self, h: Handle, style: Option<LayerStyle>) -> Result<(), Error> {
        self.check(h)?;
        if let Some(s) = style {
            if s.backgrounds.len() > 16
                || s.filters.len() > 16
                || !s.backgrounds.iter().chain(&s.mask).all(LayerFill::valid)
                || !(0.0..=128.).contains(&s.backdrop_blur)
                || !s.filters.iter().all(|f| match f {
                    Effect::Blur(r) => (0.0..=128.).contains(r),
                    Effect::Shadow(p, r, _) => {
                        p.iter().all(|v| v.is_finite() && v.abs() <= 4096.)
                            && (0.0..=128.).contains(r)
                    }
                    Effect::ColorMatrix(m) => m.iter().all(|v| v.is_finite()),
                    #[allow(unreachable_patterns)]
                    _ => false,
                })
            {
                return Err(Error::Invalid);
            }
            if self.effects.get(&h).is_some_and(|old| **old == s) {
                return Ok(());
            }
            self.effects.insert(h, Arc::new(s));
        } else if self.effects.remove(&h).is_none() {
            return Ok(());
        }
        self.invalidate_layers();
        Ok(())
    }
    pub(super) fn paint_effects(
        &mut self,
        commands: &[Draw],
        area: Rect,
        stats: &mut Stats,
        resources: &mut backend::Software,
        (first, depth): (usize, u8),
        style: &LayerStyle,
    ) -> Result<(), Error> {
        let cmd = commands[first];
        let Some(rect) = area.intersection(self.paint_region(commands, first)) else {
            return Ok(());
        };
        let [l, t, r, b] = rect.edges();
        let (w, h) = ((r - l) as u32, (b - t) as u32);
        let len = w as usize * h as usize;
        if depth >= 4 || len > 8_388_608 / (usize::from(depth) + 1) {
            return Err(Error::Surface);
        }
        let stride = self.width as usize;
        let offset =
            |i: usize| (t as usize + i / w as usize) * stride + l as usize + i % w as usize;
        let opacity = self.nodes[&cmd.node.1].opacity;
        if opacity == 0. {
            return Ok(());
        }
        let mut back = Pixmap::new(w, h).ok_or(Error::Surface)?;
        for (i, p) in back
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let [_, red, green, blue] = self.pixels[offset(i)].to_be_bytes();
            *p = [red, green, blue, 255];
        }
        let original = (opacity < 1.).then(|| back.clone());
        let mut src = Pixmap::new(w, h).ok_or(Error::Surface)?;
        // The host framebuffer is RGB. Two matte renders recover the premultiplied
        // channels and transmittance without assuming that any color is transparent.
        for matte in [0, 0xffffff] {
            self.nodes.get_mut(&cmd.node.1).unwrap().opacity = 1.;
            let rendered = self.paint_span(
                commands,
                rect,
                stats,
                resources,
                Some((first, matte, depth + 1)),
            );
            self.nodes.get_mut(&cmd.node.1).unwrap().opacity = opacity;
            rendered?;
            for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let [_, red, green, blue] = self.pixels[offset(i)].to_be_bytes();
                if matte == 0 {
                    *p = [red, green, blue, 255]
                } else {
                    p[3] = 255
                        - red
                            .saturating_sub(p[0])
                            .min(green.saturating_sub(p[1]))
                            .min(blue.saturating_sub(p[2]));
                }
            }
        }
        let [x, y, right, bottom] = cmd.bounds.edges();
        let uv = |i: usize| {
            (
                ((l - x) as f32 + (i % w as usize) as f32 + 0.5) / (right - x) as f32,
                ((t - y) as f32 + (i / w as usize) as f32 + 0.5) / (bottom - y) as f32,
            )
        };
        if !style.backgrounds.is_empty() {
            let mut bg = Pixmap::new(w, h).ok_or(Error::Surface)?;
            for (i, p) in bg.pixels_mut().iter_mut().enumerate() {
                // The compositing surface may include overflowing children or ink.
                // Only the element's own local box supplies background samples.
                let px = l + (i % w as usize) as i32;
                let py = t + (i / w as usize) as i32;
                let [cl, ct, cr, cb] = cmd.clip.edges();
                if !(cl..cr).contains(&px) || !(ct..cb).contains(&py) {
                    continue;
                }
                let Some(local) = self.nodes[&cmd.node.1].local else {
                    continue;
                };
                let [x0, y0, x1, y1] = local.edges();
                let point = self.unmap_pixel(cmd.node, px, py);
                let (u, v) = (
                    (point.x - x0 as f32) / (x1 - x0) as f32,
                    (point.y - y0 as f32) / (y1 - y0) as f32,
                );
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                for fill in &style.backgrounds {
                    let ink = fill.sample(u, v, self.accent);
                    let [_, a, b, c] = paint::solid(ink, self.accent).to_be_bytes();
                    let color = sk::ColorU8::from_rgba(a, b, c, paint::alpha(ink)).premultiply();
                    let mix = |a: u8, b: u8| {
                        (u32::from(a) + (u32::from(b) * u32::from(255 - color.alpha()) + 127) / 255)
                            .min(255) as u8
                    };
                    *p = sk::PremultipliedColorU8::from_rgba(
                        mix(color.red(), p.red()),
                        mix(color.green(), p.green()),
                        mix(color.blue(), p.blue()),
                        mix(color.alpha(), p.alpha()),
                    )
                    .unwrap();
                }
            }
            bg.draw_pixmap(
                0,
                0,
                src.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
            src = bg;
        }
        let apply = |p: &mut Pixmap, fx: &Effect| {
            primitives::effects::apply_group(p, fx, self.scale, self.accent)
        };
        for fx in &style.filters {
            apply(&mut src, fx)
        }
        if let Some(mask) = &style.mask {
            for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (u, v) = uv(i);
                let a = u16::from(paint::alpha(mask.sample(u, v, self.accent)));
                for c in p {
                    *c = ((u16::from(*c) * a + 127) / 255) as u8
                }
            }
        }
        if style.backdrop_blur > 0. {
            apply(&mut back, &Effect::Blur(style.backdrop_blur));
            for p in back.pixels_mut() {
                let c = p.demultiply();
                *p = sk::ColorU8::from_rgba(c.red(), c.green(), c.blue(), 255).premultiply()
            }
        }
        back.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &sk::PixmapPaint {
                blend_mode: style.blend,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        for (i, p) in back.pixels().iter().enumerate() {
            let mut color = u32::from_be_bytes([0, p.red(), p.green(), p.blue()]);
            if let Some(bg) = &original {
                let base = bg.pixels()[i];
                let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * opacity).round() as u8;
                color = u32::from_be_bytes([
                    0,
                    mix(base.red(), p.red()),
                    mix(base.green(), p.green()),
                    mix(base.blue(), p.blue()),
                ]);
            }
            self.pixels[offset(i)] = color;
        }
        stats.composition_bytes = stats.composition_bytes.max(len * 12);
        Ok(())
    }
}
