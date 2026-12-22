//! Use the current framebuffer as a working surface. Each pass samples a
//! distinct saved texture. Restore the destination behind the filtered source.
use super::*;
enum Space {
    Normalized,
    PhysicalAngles,
    DeviceStops,
}

fn pass(rect: Rect, op: f32) -> Instance {
    let mut q = quad(rect, rect, op, 1.);
    let [l, t, r, b] = edges(rect);
    q[8] = [l, t, r - l, b - t];
    q
}
impl Scene {
    pub(super) fn direct_fx(&self, h: Handle) -> bool {
        let n = &self.nodes[&h.1];
        self.native_effects
            && !self.polygons.contains_key(&h)
            && self.effect_tile(h)
            && n.local.is_some()
            && !n.transformed
            && self
                .effects
                .get(&h)
                .is_none_or(|v| matches!(v.blend, BlendMode::SourceOver | BlendMode::Screen))
    }
}
impl Graphics {
    fn save_fx(&mut self, r: Rect) -> Result<(), Error> {
        self.driver.save(r.edges()).map_err(|_| Error::Surface)
    }
    fn apply_fx(&mut self, r: Rect, q: Instance, stats: &mut Stats) -> Result<(), Error> {
        self.save_fx(r)?;
        #[cfg(not(target_arch = "wasm32"))]
        self.driver.restore_filter(r.edges(), q);
        #[cfg(target_arch = "wasm32")]
        {
            self.driver.clear(r.edges(), [0.; 4]);
            self.driver.restore(q);
        }
        stats.gpu_effect_passes += 1;
        Ok(())
    }
    fn blur_fx(
        &mut self,
        r: Rect,
        sigma: f32,
        boxes: bool,
        extend: bool,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        if sigma <= 0. {
            return Ok(());
        }
        if self.multiscale && sigma > 16. && !boxes {
            let [x, y, b, d] = r.edges();
            if b - x >= 4 && d - y >= 4 {
                let half = Rect::new(x, y, x + (b - x + 1) / 2, y + (d - y + 1) / 2)
                    .ok_or(Error::Surface)?;
                self.save_fx(r)?;
                self.driver.clear(r.edges(), [0.; 4]);
                let mut down = pass(r, 21.);
                down[0] = edges(half);
                down[7][3] = f32::from(extend);
                self.driver.restore(down);
                stats.gpu_blur_levels += 1;
                stats.gpu_effect_passes += 2;
                self.blur_fx(half, sigma * 0.5, false, extend, stats)?;
                self.save_fx(half)?;
                self.driver.clear(r.edges(), [0.; 4]);
                let mut up = pass(half, 22.);
                up[0] = edges(r);
                up[7][3] = f32::from(extend);
                self.driver.restore(up);
                return Ok(());
            }
        }
        let mut q = pass(r, 11.);
        q[7][3] = f32::from(extend);
        let approx = !boxes && sigma > 16.;
        let boxes = boxes || approx;
        if boxes {
            let radius = if approx {
                ((sigma * sigma + 0.25).sqrt() - 0.5).round()
            } else {
                sigma.floor()
            };
            if radius > 1024. {
                return Err(Error::Surface);
            }
            q[7][2] = radius;
            q[1][2] = -1.;
            q[1][3] = 1. / (2. * radius + 1.);
        } else {
            let weights = primitives::effects::gaussian_kernel(sigma);
            let radius = weights.len() / 2;
            q[7][2] = radius as f32;
            q[1][2] = sigma;
            q[1][3] = weights[radius];
            for (k, w) in weights[radius..].iter().take(20).enumerate() {
                q[2 + k / 4][k % 4] = *w;
            }
            if radius <= 2 {
                q[1][2] = -2.;
                return self.apply_fx(r, q, stats);
            }
        }
        for _ in 0..if boxes { 3 } else { 1 } {
            for axis in [[1., 0.], [0., 1.]] {
                q[1][..2].copy_from_slice(&axis);
                self.apply_fx(r, q, stats)?;
            }
        }
        Ok(())
    }
    fn fill_fx(
        &mut self,
        r: Rect,
        local: Rect,
        fill: &PreciseFill,
        mask: Option<MaskComposite>,
        space: Space,
        stats: &mut Stats,
    ) {
        let mut q = quad(local, r, if mask.is_some() { 14. } else { 15. }, 1.);
        q[7][3] = f32::from(fill.repeat);
        let [l, t, x, y] = edges(local);
        match fill.field {
            Field::Solid(_) => {}
            Field::Linear {
                start: [a, b],
                end: [c, d],
            } => {
                q[7][2] = if matches!(space, Space::DeviceStops) {
                    5.
                } else {
                    1.
                };
                q[4] = [a, b, c - a, d - b];
            }
            Field::Radial {
                center: [a, b],
                radii: [c, d],
            } => {
                q[7][2] = 2.;
                q[4] = [a, b, c, d];
            }
            Field::Conic {
                center: [a, b],
                turns,
            } => {
                q[7][2] = 3.;
                q[4] = [a, b, turns, 0.];
            }
        }
        q[8] = if !matches!(space, Space::Normalized) {
            [x - l, y - t, 0., 0.]
        } else {
            [1., 1., 0., 0.]
        };
        let c = |[r, g, b, a]: [f32; 4]| [r * a, g * a, b * a, a];
        for (i, pair) in fill.stops.windows(2).enumerate() {
            let [(a, ca), (b, cb)] = [pair[0], pair[1]];
            // Interior coincident stops have empty half-open domains. End
            // intervals still extend outside the ramp when not repeating.
            if a == b && i > 0 && i + 2 < fill.stops.len() {
                continue;
            }
            q[2] = c(ca);
            q[3] = c(cb);
            q[5] = [a, b, fill.stops[0].0, fill.stops.last().unwrap().0];
            q[6] = [
                if i == 0 { -f32::MAX } else { a },
                if i + 2 == fill.stops.len() {
                    f32::MAX
                } else {
                    b
                },
                0.,
                0.,
            ];
            q[6][2] = match mask {
                Some(MaskComposite::Add) => 1.,
                Some(MaskComposite::Subtract) => 2.,
                Some(MaskComposite::Exclude) => 3.,
                _ => 0.,
            };
            self.driver.add(q);
            stats.gpu_effect_passes += 1;
        }
    }
    fn fields_fx(&mut self, s: &Scene, h: Handle, r: Rect, mask: bool, stats: &mut Stats) {
        let local = s.nodes[&h.1].local.unwrap();
        if let Some(st) = s.effects.get(&h) {
            let fields = if mask {
                st.mask.as_slice()
            } else {
                &st.backgrounds
            };
            for f in fields {
                let straight = |ink| {
                    let [_, a, b, c] = paint::solid(ink, s.accent).to_be_bytes();
                    [a, b, c, paint::alpha(ink)].map(|v| v as f32 / 255.)
                };
                let stops = if let Field::Solid(ink) = f.field {
                    vec![(0., straight(ink)), (1., straight(ink))]
                } else {
                    f.stops.iter().map(|(t, c)| (*t, straight(*c))).collect()
                };
                let fill = PreciseFill {
                    field: f.field.clone(),
                    repeat: false,
                    stops,
                };
                self.fill_fx(
                    r,
                    local,
                    &fill,
                    mask.then_some(MaskComposite::Intersect),
                    Space::Normalized,
                    stats,
                );
            }
        }
        if let Some(st) = s.precise.get(&h) {
            for fill in if mask {
                st.mask.as_slice()
            } else {
                &st.backgrounds
            } {
                self.fill_fx(
                    r,
                    local,
                    fill,
                    mask.then_some(MaskComposite::Intersect),
                    Space::PhysicalAngles,
                    stats,
                )
            }
        }
        if !mask && let Some(fill) = s.relative.get(&h) {
            self.fill_fx(
                r,
                local,
                &fill.resolve(local, s.scale),
                None,
                Space::DeviceStops,
                stats,
            );
        }
    }
    pub(super) fn begin_fx(
        &mut self,
        s: &Scene,
        h: Handle,
        r: Rect,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        #[cfg(not(target_arch = "wasm32"))]
        self.driver.enable_effects().map_err(|_| Error::Surface)?;
        let node = &s.nodes[&h.1];
        #[cfg(not(target_arch = "wasm32"))]
        if node.outer_outline.is_some() && node.outline_pattern != OutlinePattern::Solid {
            self.driver
                .enable_detail_effects()
                .map_err(|_| Error::Surface)?;
        }
        if node.opacity < 1. {
            self.save_fx(r)?;
        }
        if let Some(st) = s.effects.get(&h)
            && st.backdrop_blur > 0.
        {
            self.save_fx(r)?;
            self.blur_fx(r, st.backdrop_blur * s.scale, false, true, stats)?;
            let mut q = pass(r, 19.);
            q[1] = node
                .draw
                .and_then(|d| d.clip.intersection(node.local?))
                .map(edges)
                .unwrap_or_default();
            self.driver.restore(q);
        }
        self.save_fx(r)?;
        self.driver.clear(r.edges(), [0.; 4]);

        Ok(())
    }
    pub(super) fn end_fx(
        &mut self,
        s: &Scene,
        h: Handle,
        r: Rect,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        // Clip the painted subtree before backgrounds and filters, as in paint_effects.
        let n = &s.nodes[&h.1];
        if n.clip_radius > 0. || n.radial_mask.is_some() {
            let mut q = quad(n.local.unwrap(), r, 14., 1.);
            q[1] = n.paint_edges();
            q[5] = [n.clip_radius * s.scale; 4];
            q[7][2] = 4.;
            if let Some(mask) = n.radial_mask {
                let m = mask.resolve(q[1], s.scale);
                q[2] = [m.center[0], m.center[1], m.radii[0], m.radii[1]];
                q[3] = [m.alpha[0], m.alpha[1], 0., 0.];
                q[7][3] = 1.;
            }
            self.driver.add(q);
            stats.gpu_effect_passes += 1;
        }
        if (s.effects.get(&h).is_some_and(|v| !v.backgrounds.is_empty())
            || s.relative.contains_key(&h)
            || s.precise.get(&h).is_some_and(|v| !v.backgrounds.is_empty()))
            && let Some(clip) = r.intersection(s.nodes[&h.1].local.unwrap())
        {
            self.save_fx(r)?;
            self.driver.clear(r.edges(), [0.; 4]);
            self.fields_fx(s, h, clip, false, stats);
            self.driver.restore(pass(r, 18.));
        }
        if let Some(st) = s.effects.get(&h) {
            for fx in &st.filters {
                match *fx {
                    Effect::Blur(v) => self.blur_fx(r, v * s.scale, true, false, stats)?,
                    Effect::GaussianBlur(v) => self.blur_fx(r, v * s.scale, false, false, stats)?,
                    Effect::Shadow([x, y], v, ink) => {
                        self.save_fx(r)?;
                        let mut q = pass(r, 12.);
                        q[2] = rgba(ink, s.accent);
                        q[3] = [x * s.scale, y * s.scale, 0., 0.];
                        if q[3][0].fract() != 0. || q[3][1].fract() != 0. {
                            #[cfg(not(target_arch = "wasm32"))]
                            self.driver
                                .enable_detail_effects()
                                .map_err(|_| Error::Surface)?;
                            q[7][0] = 26.;
                        }
                        self.apply_fx(r, q, stats)?;
                        self.blur_fx(r, v * s.scale * 0.5, false, false, stats)?;
                        self.driver.restore(pass(r, 18.));
                    }
                    Effect::ColorMatrix(m) => {
                        let mut q = pass(r, 13.);
                        for i in 0..4 {
                            q[i + 2].copy_from_slice(&m[5 * i..5 * i + 4]);
                            q[6][i] = m[5 * i + 4];
                        }
                        self.apply_fx(r, q, stats)?;
                    }
                    Effect::ComponentTransfer(a, b) => {
                        let mut q = pass(r, 13.);
                        q[7][2] = 1.;
                        for i in 0..4 {
                            q[i + 2][i] = a[i];
                        }
                        q[6] = b;
                        self.apply_fx(r, q, stats)?;
                    }
                }
            }
        }
        self.fields_fx(s, h, r, true, stats);
        if let Some(stack) = s.mask_stacks.get(&h) {
            self.save_fx(r)?;
            self.driver.clear(r.edges(), [0.; 4]);
            for (i, (op, fill)) in stack.iter().enumerate() {
                let op = if i == 0 { MaskComposite::Add } else { *op };
                self.fill_fx(
                    r,
                    s.nodes[&h.1].local.unwrap(),
                    fill,
                    Some(op),
                    Space::PhysicalAngles,
                    stats,
                );
            }
            self.driver.restore(pass(r, 23.));
            stats.gpu_effect_passes += 1;
        }
        let opacity = s.nodes[&h.1].opacity;
        let screen = s
            .effects
            .get(&h)
            .is_some_and(|v| v.blend == BlendMode::Screen);
        self.driver.restore(pass(r, if screen { 25. } else { 10. }));
        if opacity < 1. {
            let mut q = pass(r, 20.);
            q[7][1] = opacity;
            self.driver.restore(q);
            stats.gpu_effect_passes += 1;
        }
        stats.gpu_effect_passes += 1;
        Ok(())
    }
    pub(super) fn inset_fx(
        &mut self,
        s: &Scene,
        h: Handle,
        r: Rect,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let Some(m) = s.padding_mask(h) else {
            return Ok(());
        };
        for sh in s.nodes[&h.1].inset_shadows.iter().rev() {
            let mut q = pass(r, 16.);
            let [l, t, b, d] = m.edges;
            let [x, y, z] = [sh.x, sh.y, sh.spread].map(|v| v * s.scale);
            q[1] = [l + x + z, t + y + z, b + x - z, d + y - z];
            q[5] = m.radii.map(|a| if a == 0. { 0. } else { (a - z).max(0.) });
            let mut tint = pass(r, 17.);
            tint[1] = m.edges;
            tint[5] = m.radii;
            tint[2] = rgba(sh.color, s.accent);
            let sigma = sh.blur * s.scale * 0.5;
            let key = (q, tint, sigma, self.multiscale);
            if self.inset_key.as_ref() == Some(&key) && self.driver.reuse_box(pass(r, 18.)) {
                // A retained tint is already premultiplied. Composite it over
                // the content directly instead of saving and restoring that content.
                stats.gpu_effect_hits += 1;
                continue;
            }
            self.save_fx(r)?;
            self.driver.clear(r.edges(), [0.; 4]);
            self.driver.add(q);
            self.blur_fx(r, sigma, false, false, stats)?;
            self.apply_fx(r, tint, stats)?;
            self.driver
                .remember_box(r.edges())
                .map_err(|_| Error::Surface)?;
            self.inset_key = Some(key);
            self.driver.restore(pass(r, 10.));
        }
        Ok(())
    }
}
