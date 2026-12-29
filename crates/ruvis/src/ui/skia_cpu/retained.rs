//! Ordered Skia display list shared by the raster and external surface targets.
//! A command can move above a cached plane only if its output cannot affect
//! any later retained command (including backdrop reads and shadow extents).
use super::*;
use backend::Frame;
mod underlay;
use std::rc::Rc;

#[derive(Clone, PartialEq)]
struct Clip([f32; 4], [f32; 4]);
impl Clip {
    fn shape(&self) -> sk::RRect {
        let [l, t, r, b] = self.0;
        sk::RRect::new_rect_radii(
            sk::Rect::new(l, t, r, b),
            &self.1.map(|v| sk::Vector::new(v, v)),
        )
    }
}
#[derive(PartialEq)]
struct TextKey {
    style: TextStyle,
    ty: Option<Rc<Shaping>>,
    runs: Vec<TextRun>,
    insets: [f32; 3],
    layout: [f32; 4],
    offset: [f32; 2],
}
#[derive(PartialEq)]
struct Key {
    bounds: Rect,
    clip: Rect,
    scale: f32,
    accent: u32,
    visual: Visual,
    decoration: Decoration,
    widths: [f32; 4],
    shadows: Vec<Shadow>,
    shadow_clip: Option<Rect>,
    gradient: Option<GradientFill>,
    blur: f32,
    clips: Vec<Clip>,
    text: Option<Box<TextKey>>,
    fit: ImageFit,
    position: [f32; 2],
}
struct Command {
    key: Key,
    picture: Option<sk::Picture>,
    area: Rect,
    base: bool,
}
impl Command {
    fn play(&self, c: &sk::Canvas, st: &mut Stats) {
        if let Some(picture) = &self.picture {
            c.draw_picture(picture, None, None);
        } else if let Visual::Panel(ink, radius) = self.key.visual {
            // Avoid a separate native recording arena for a single primitive.
            let mark = c.save();
            for clip in &self.key.clips {
                c.clip_rrect(clip.shape(), None, true);
            }
            c.clip_rect(rect(self.key.clip), None, false);
            let r = rect(self.key.bounds);
            let shape = Clip(
                [r.left, r.top, r.right, r.bottom],
                [radius * self.key.scale; 4],
            )
            .shape();
            let mut p = sk::Paint::default();
            p.set_anti_alias(true)
                .set_color(color(ink, self.key.accent));
            c.draw_rrect(shape, &p);
            c.restore_to_count(mark);
        }
        st.painted += 1;
        match self.key.visual {
            Visual::Text(..) => st.skia_draws[1] += 1,
            Visual::Panel(..) => st.skia_draws[0] += 1,
            _ => {}
        }
        st.skia_shadows += self.key.shadows.len();
        st.skia_blurs += usize::from(self.key.blur > 0.);
    }
    fn input(&self) -> Rect {
        let extra = (self.key.blur * 4.).ceil() as i32;
        let [l, t, r, b] = self.area.edges();
        Rect::new(
            l.saturating_sub(extra),
            t.saturating_sub(extra),
            r.saturating_add(extra),
            b.saturating_add(extra),
        )
        .unwrap()
    }
}
fn shader(g: GradientFill, r: sk::Rect, accent: u32) -> Option<sk::Shader> {
    let pt = |v: [f32; 2]| (r.left + v[0] * r.width(), r.top + v[1] * r.height());
    #[allow(deprecated)]
    match g {
        GradientFill::Linear(g) => sk::gradient_shader::linear(
            (pt(g.start), pt(g.end)),
            &[color(g.from, accent), color(g.to, accent)][..],
            None,
            sk::TileMode::Clamp,
            None,
            None,
        ),
        GradientFill::Background(g) => sk::gradient_shader::linear(
            (pt(g.start), pt(g.end)),
            &g.stops.map(|(_, c)| color(c, accent))[..],
            Some(&g.stops.map(|(x, _)| x)[..]),
            sk::TileMode::Clamp,
            None,
            None,
        ),
    }
}
impl Key {
    fn record(self, n: &Node, fonts: &mut paint::Fonts, viewport: Rect) -> Option<Command> {
        if matches!(self.visual, Visual::Panel(..))
            && self.decoration.border.is_none()
            && self.decoration.radii == [0.; 4]
            && self.gradient.is_none()
            && self.shadow_clip.is_none()
            && self.shadows.is_empty()
            && self.blur == 0.
        {
            return Some(Command {
                area: self.clip,
                key: self,
                picture: None,
                base: false,
            });
        }
        let mut recorder = sk::PictureRecorder::new();
        let c = recorder.begin_recording(rect(viewport), true);
        let mut area = self.clip;
        let r = rect(self.bounds);
        let mut brush = sk::Paint::default();
        brush.set_anti_alias(true);
        for clip in &self.clips {
            c.clip_rrect(clip.shape(), None, true);
        }
        let radius = match self.visual {
            Visual::Panel(_, v) => v,
            _ => 0.,
        };
        let radii = if self.decoration.radii == [0.; 4] {
            [radius; 4]
        } else {
            self.decoration.radii
        }
        .map(|v| v * self.scale);
        let shape = Clip([r.left, r.top, r.right, r.bottom], radii).shape();
        if let Some(sc) = self.shadow_clip {
            area = area.bounding_box(sc);
            let mark = c.save();
            c.clip_rect(rect(sc), None, false);
            for sh in self.shadows.iter().rev() {
                let x = sh.x * self.scale;
                let y = sh.y * self.scale;
                let spread = sh.spread * self.scale;
                let rr = Clip(
                    [
                        r.left + x - spread,
                        r.top + y - spread,
                        r.right + x + spread,
                        r.bottom + y + spread,
                    ],
                    radii.map(|v| (v + spread).max(0.)),
                )
                .shape();
                let mut p = sk::Paint::default();
                p.set_anti_alias(true)
                    .set_color(color(sh.color, self.accent));
                if sh.blur > 0. {
                    p.set_mask_filter(sk::MaskFilter::blur(
                        sk::BlurStyle::Normal,
                        sh.blur * self.scale * 0.5,
                        None,
                    )?);
                }
                c.draw_rrect(rr, &p);
            }
            c.restore_to_count(mark);
        }
        c.clip_rect(rect(self.clip), None, false);
        if self.blur > 0. {
            let mark = c.save();
            c.clip_rrect(shape, None, true);
            let filter =
                sk::image_filters::blur((self.blur, self.blur), sk::TileMode::Clamp, None, None)?;
            c.save_layer(&sk::canvas::SaveLayerRec::default().backdrop(&filter));
            c.restore_to_count(mark);
        }
        match &self.visual {
            Visual::Panel(ink, _) => {
                if !matches!(self.gradient, Some(GradientFill::Linear(_)))
                    && paint::alpha(*ink) != 0
                {
                    brush.set_color(color(*ink, self.accent));
                    c.draw_rrect(shape, &brush);
                }
                if let Some(g) = self.gradient {
                    brush
                        .set_color(sk::Color::WHITE)
                        .set_shader(shader(g, r, self.accent)?);
                    c.draw_rrect(shape, &brush);
                }
                if let Some(ink) = self.decoration.border {
                    let [l, t, right, b] = self.widths;
                    if self.widths != [0.; 4] {
                        let inner = Clip(
                            [r.left + l, r.top + t, r.right - right, r.bottom - b],
                            std::array::from_fn(|i| {
                                (radii[i] - [l.max(t), t.max(right), b.max(right), b.max(l)][i])
                                    .max(0.)
                            }),
                        )
                        .shape();
                        let mut p = sk::Paint::default();
                        p.set_color(color(ink, self.accent)).set_anti_alias(true);
                        if r.width() > l + right && r.height() > t + b {
                            c.draw_drrect(shape, inner, &p);
                        } else {
                            c.draw_rrect(shape, &p);
                        }
                    }
                }
            }
            Visual::Text(_, _, _, ink) => {
                let [x, y, _, _] = self.bounds.edges();
                let [l, t, _] = n.text_insets.map(|v| (v * self.scale).round() as i32);
                if !draw_label(c, n, fonts, self.scale, [x + l, y + t], *ink, self.accent) {
                    return None;
                }
            }
            Visual::Vector(v) => {
                if matches!(
                    v.0.as_ref(),
                    primitives::Geometry::Mixed(_) | primitives::Geometry::Canvas(_)
                ) {
                    return None;
                }
                let view =
                    tiny_skia::Transform::from_row(self.scale, 0., 0., self.scale, r.left, r.top);
                for (shape, matrix) in v.instances() {
                    brush.set_color(color(shape.ink, self.accent));
                    c.draw_path(
                        &device_path(&shape.path, shape.rule, view.pre_concat(matrix)),
                        &brush,
                    );
                }
            }
            Visual::Picture(src) => {
                let pix = src.0.bitmap()?;
                let size = [pix.width() as f32, pix.height() as f32];
                let info = sk::ImageInfo::new(
                    (pix.width() as i32, pix.height() as i32),
                    sk::ColorType::RGBA8888,
                    sk::AlphaType::Premul,
                    None,
                );
                // The source is immutable and the SkData owner outlives any
                // picture or GPU upload referencing these premultiplied bytes.
                struct SharedBitmap(Image);
                impl AsRef<[u8]> for SharedBitmap {
                    fn as_ref(&self) -> &[u8] {
                        self.0.0.bitmap().expect("validated bitmap").data()
                    }
                }
                let img = sk::images::raster_from_data(
                    &info,
                    sk::Data::new_with_owner(SharedBitmap(src.clone())),
                    info.min_row_bytes(),
                )?;
                let tr = self
                    .fit
                    .mapping(r.width(), r.height(), size, self.scale, self.position);
                let dst = sk::Rect::from_xywh(
                    r.left + tr.tx,
                    r.top + tr.ty,
                    tr.sx * size[0],
                    tr.sy * size[1],
                );
                c.clip_rrect(shape, None, true);
                c.draw_image_rect_with_sampling_options(
                    img,
                    None,
                    dst,
                    sk::FilterMode::Linear,
                    &brush,
                );
            }
            _ => return None,
        }
        let picture = recorder.finish_recording_as_picture(None)?;
        if matches!(self.visual, Visual::Text(..)) {
            let b = picture.cull_rect();
            if let Some(ink) = Rect::new(
                b.left.floor() as i32,
                b.top.floor() as i32,
                b.right.ceil() as i32,
                b.bottom.ceil() as i32,
            )
            .and_then(|x| x.intersection(area))
            {
                area = ink;
            }
        }
        Some(Command {
            key: self,
            picture: Some(picture),
            area,
            base: false,
        })
    }
}
fn compile(
    s: &mut Scene,
    commands: &[Draw],
    old: &[Command],
    viewport: Rect,
) -> Option<Vec<Command>> {
    let mut list = Vec::with_capacity(commands.len());
    let mut clips: Vec<(usize, Clip)> = Vec::new();
    for (i, d) in commands.iter().enumerate() {
        while clips.last().is_some_and(|(end, _)| *end <= i) {
            clips.pop();
        }
        let n = &s.nodes[&d.node.1];
        if n.transformed
            || n.has_editor()
            || n.native
            || n.opacity != 1.
            || n.clip_radius != 0.
            || n.radial_mask.is_some()
            || n.border_colors.is_some()
            || n.indicator.is_some()
            || n.inset_outline.is_some()
            || n.outer_outline.is_some()
            || s.draws_focus_ring(d.node)
            || n.text_shadows.is_some()
            || n.selected_text.is_some()
            || n.background_image.is_some()
            || n.image_background.is_some()
            || n.image_box.is_some()
            || !n.inset_shadows.is_empty()
            || n.text_background.is_some()
            || n.prefix.is_some()
            || n.flow.is_some()
            || n.inline_flow.is_some()
            || n.runs.iter().any(|r| r.underline)
            || n.typography.as_ref().is_some_and(|t| {
                t.underline.is_some()
                    || !t.variations.is_empty()
                    || t.spans
                        .iter()
                        .any(|v| v.strike || v.overline || v.background.is_some())
            })
            || s.has_fields(d.node)
            || s.scrollbars(d.node).iter().any(Option::is_some)
            || n.border_pattern != OutlinePattern::Solid
        {
            return None;
        }
        let blur = if let Some(f) = s.effects.get(&d.node) {
            if f.mask.is_some()
                || !f.filters.is_empty()
                || !f.backgrounds.is_empty()
                || f.blend != BlendMode::SourceOver
            {
                return None;
            }
            f.backdrop_blur * s.scale
        } else {
            0.
        };
        let decorated = n.gradient.is_some()
            || n.decoration.border.is_some()
            || !n.shadows().is_empty()
            || blur > 0.;
        if !matches!(n.visual, Visual::Empty) || decorated {
            let text = matches!(n.visual, Visual::Text(..)).then(|| {
                Box::new(TextKey {
                    style: n.text_style.clone(),
                    ty: n.typography.clone(),
                    runs: n.runs.clone(),
                    insets: n.text_insets,
                    layout: n.layout_bounds,
                    offset: n.lcd_offset(s.scale),
                })
            });
            if decorated && !matches!(n.visual, Visual::Panel(..) | Visual::Empty) {
                return None;
            }
            let key = Key {
                bounds: d.bounds,
                clip: d.clip,
                scale: s.scale,
                accent: s.accent,
                visual: if matches!(n.visual, Visual::Empty) {
                    Visual::Panel(Ink::Rgba(0), 0.)
                } else {
                    n.visual.clone()
                },
                decoration: n.decoration.clone(),
                widths: paint::widths(s.layout.layout(d.node.1).ok()?.border, s.scale),
                shadows: n.shadows().to_vec(),
                shadow_clip: n.shadow_clip,
                gradient: n.gradient,
                blur,
                clips: clips.iter().map(|v| v.1.clone()).collect(),
                text,
                fit: n.fit,
                position: n.image_position,
            };
            let op = if let Some(hit) = old.get(list.len()).filter(|x| x.key == key) {
                Command {
                    key,
                    picture: hit.picture.clone(),
                    area: hit.area,
                    base: false,
                }
            } else {
                key.record(n, &mut s.fonts, viewport)?
            };
            list.push(op);
        }
        if n.end > i + 1
            && let Some(mask) = s.child_mask(d.node)
        {
            clips.push((n.end, Clip(mask.edges, mask.radii)));
        }
    }
    Some(list)
}

#[derive(Default)]
pub(in crate::ui) struct Retained {
    pub(in crate::ui) budget: usize,
    pub(in crate::ui) active: bool,
    list: Vec<Command>,
    size: [u32; 2],
    plane: underlay::Underlay,
    cost: usize,
}
fn partition(list: &mut [Command]) {
    // Bound reverse intersection tests. Beyond this point use a single
    // immutable plane, never reorder unproven dependencies.
    let dense = list.len() > 4096;
    let mut reads = Vec::<Rect>::new();
    for op in list.iter_mut().rev() {
        op.base = dense
            || op.key.blur > 0.
            || op.key.gradient.is_some()
            || !op.key.shadows.is_empty()
            || reads.iter().any(|r| r.intersection(op.area).is_some());
        if op.base {
            reads.push(op.input());
        }
    }
}
fn cost(list: &[Command]) -> usize {
    list.iter()
        .map(|op| {
            op.picture
                .as_ref()
                .map_or(0, |p| p.approximate_bytes_used())
                + std::mem::size_of::<Command>()
                + op.key
                    .text
                    .as_ref()
                    .map_or(0, |k| k.runs.iter().map(|r| r.text.len()).sum::<usize>())
                + match &op.key.visual {
                    Visual::Text(t, ..) => t.len(),
                    Visual::Picture(_) => 0, // decoded bitmap is shared, accounted by the image owner
                    _ => 0,
                }
        })
        .sum()
}
fn flush(pixels: &mut [u32], stride: usize, parts: &[Rect]) {
    for r in parts {
        let [l, t, x, y] = r.edges();
        for line in t..y {
            let row = line as usize * stride;
            for p in &mut pixels[row + l as usize..row + x as usize] {
                *p &= 0xffffff;
            }
        }
    }
}
impl Retained {
    pub(in crate::ui) fn underlay_bytes(&self) -> usize {
        self.plane.bytes()
    }
    pub(in crate::ui) fn bytes(&self) -> usize {
        self.plane.bytes() + self.cost
    }
}
impl Retained {
    pub(in crate::ui) fn paint(
        &mut self,
        frame: Frame<'_>,
        s: &mut Scene,
        st: &mut Stats,
        pixels: &mut [u32],
    ) -> Result<(), Error> {
        let size = s.physical_size();
        let viewport = Rect::new(0, 0, size[0] as i32, size[1] as i32).ok_or(Error::Surface)?;
        let stride = size[0] as usize;
        if size != self.size {
            self.list.clear();
            self.plane = Default::default();
        }
        let mut list = compile(s, frame.commands, &self.list, viewport).ok_or(Error::Invalid)?;
        if self.budget != 0 {
            partition(&mut list);
        }
        let required = cost(&list);
        // A plain list can restore its dirty rects from the clear color.
        // Keep a sparse underlay only where foreground may need restoring.
        let needs_plane = list.iter().any(|op| op.base);
        let mut cache = self.budget != 0 && required <= self.budget;
        let budget = self.budget.saturating_sub(required);
        let mut reused = cache
            && self.active
            && !self.list.is_empty()
            && list.iter().filter(|x| x.base).map(|x| &x.key).eq(self
                .list
                .iter()
                .filter(|x| x.base)
                .map(|x| &x.key));
        if reused && needs_plane && !self.plane.extend(pixels, stride, viewport, &list, budget) {
            // Growing coverage exhausted the budget. Rebuild from the new
            // base and try again with only this frame's overlays.
            reused = false;
        }
        if !reused {
            self.plane = Default::default();
            st.damage = Some(viewport);
            st.regions.push(viewport);
            if !draw(pixels, stride, viewport, |c| {
                c.clear(sk::Color::WHITE);
                for op in list.iter().filter(|op| op.base) {
                    op.play(c, st);
                }
            }) {
                return Err(Error::Surface);
            }
            if cache && needs_plane && !self.plane.extend(pixels, stride, viewport, &list, budget) {
                self.plane = Default::default();
                cache = false;
            }
        } else {
            st.retained_draws = list.iter().filter(|x| x.base).count();
            let mut a = list.iter().filter(|x| !x.base);
            let mut b = self.list.iter().filter(|x| !x.base);
            loop {
                let pair = (a.next(), b.next());
                if matches!(pair, (None, None)) {
                    break;
                }
                if matches!(pair,(Some(x),Some(y)) if x.key==y.key) {
                    continue;
                }
                for op in [pair.0, pair.1].into_iter().flatten() {
                    if let Some(r) = op.area.intersection(viewport) {
                        st.regions.push(r);
                    }
                }
            }
            if st.regions.len() > 192 {
                st.regions = vec![viewport];
            }
            for r in &st.regions {
                if needs_plane {
                    self.plane.restore(pixels, stride, *r);
                } else {
                    let [l, t, x, y] = r.edges();
                    for line in t..y {
                        let row = line as usize * stride;
                        pixels[row + l as usize..row + x as usize].fill(0x00ffffff);
                    }
                }
            }
        }
        if !st.regions.is_empty() {
            let mut parts = std::mem::take(&mut st.regions);
            parts.dedup();
            if !draw(pixels, stride, viewport, |c| {
                let mut region = sk::Region::new();
                for r in &parts {
                    let [l, t, x, y] = r.edges();
                    region.op_rect(sk::IRect::new(l, t, x, y), sk::region::RegionOp::Union);
                }
                c.clip_region(&region, None);
                for op in list.iter().filter(|v| !v.base) {
                    if parts.iter().any(|r| r.intersection(op.area).is_some()) {
                        op.play(c, st);
                    }
                }
            }) {
                return Err(Error::Surface);
            }
            st.damage = parts.iter().copied().reduce(|a, b| a.bounding_box(b));
            flush(pixels, stride, &parts);
            st.regions = parts;
        }
        self.active = true;
        self.size = size;
        self.cost = if cache { required } else { 0 };
        self.list = if cache { list } else { Vec::new() };
        Ok(())
    }
}

impl Scene {
    /// Submit a complete frame to a host-owned, physical-size Skia surface.
    /// The host owns device selection, synchronization, presentation and context recovery.
    /// This path never substitutes software rasterization for unsupported primitives.
    /// Interleaving with CPU rendering forces reconstruction on the next CPU frame.
    pub fn render_skia_surface(&mut self, target: &mut sk::Surface) -> Result<Stats, Error> {
        if target.width() != self.width as i32 || target.height() != self.height as i32 {
            return Err(Error::Surface);
        }
        #[cfg(feature = "texture-d3d11")]
        if !self.textures.is_empty() {
            return Err(Error::Surface);
        }
        self.invalidate_layers();
        let result = self.render_to(|s, _, st| {
            let viewport =
                Rect::new(0, 0, s.width as i32, s.height as i32).ok_or(Error::Surface)?;
            let commands = std::mem::take(&mut s.list);
            let list = compile(s, &commands, &[], viewport);
            s.list = commands;
            let list = list.ok_or(Error::Invalid)?;
            let c = target.canvas();
            let save = c.save();
            c.reset_matrix();
            c.clear(sk::Color::WHITE);
            for op in list {
                op.play(c, st);
            }
            c.restore_to_count(save);
            Ok(())
        });
        self.retained = Retained::default();
        self.invalidate_layers();
        result
    }
}
