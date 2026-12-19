//! Bounded isolated canvas batches. The GPU reads little-endian vec4 records
//! from the existing RGBA atlas. Offsets are in records, not individual texels.
use super::*;
use brush::Geometry;
#[derive(Clone)]
pub(super) struct Op {
    pub(super) shape: Vector,
    pub(super) state: State,
    pub(super) image: Option<Image>,
}
impl Canvas2D {
    /// Record solid paths and opt into bounded GPU paint and compositing batches.
    /// Unsupported batches replay on the CPU. Check the result of sync.
    pub fn accelerated(w: u32, h: u32) -> Result<Self, Error> {
        let mut c = Self::recording(w, h)?;
        c.recording.as_mut().unwrap().advanced = true;
        Ok(c)
    }
    pub(super) fn record_advanced(&mut self, path: &Path, rule: FillRule, stroke: bool) -> bool {
        let Some(r) = self.recording.as_ref() else {
            return false;
        };
        if !r.advanced || r.raster {
            return false;
        }
        let s = &self.state;
        if r.ops.is_empty()
            && s.clip.is_none()
            && s.filters.is_empty()
            && s.shadow.is_none()
            && s.alpha == 1.
            && s.composite == BlendMode::SourceOver
            && matches!(if stroke { &s.stroke } else { &s.fill }, Brush::Solid(_))
        {
            return false;
        }
        let mut state = s.clone();
        if stroke {
            state.fill = state.stroke.clone()
        }
        self.push_op(path, rule, state, None)
    }
    pub(super) fn record_clear(&mut self, path: &Path) -> bool {
        if !self
            .recording
            .as_ref()
            .is_some_and(|r| r.advanced && !r.raster)
        {
            return false;
        }
        let state = State {
            composite: BlendMode::DestinationOut,
            fill: Brush::Solid([0, 0, 0, 255]),
            clip: self.state.clip.clone(),
            clip_paths: self.state.clip_paths.clone(),
            ..Default::default()
        };
        self.push_op(path, FillRule::Winding, state, None)
    }
    pub(super) fn record_image(&mut self, path: &Path, image: &Image, m: Matrix) -> bool {
        if !self
            .recording
            .as_ref()
            .is_some_and(|r| r.advanced && !r.raster)
        {
            return false;
        }
        let mut state = self.state.clone();
        state.transform = m;
        self.push_op(path, FillRule::Winding, state, Some(image.clone()))
    }
    fn push_op(&mut self, path: &Path, rule: FillRule, state: State, image: Option<Image>) -> bool {
        let r = self.recording.as_mut().unwrap();
        if r.packet.0.len() + r.ops.len() >= 64 {
            self.resources.fallback(CanvasFallback::RecordingLimit);
            return false;
        }
        let Ok(shape) = Vector::path(path.clone(), Some((Ink::Rgb(0), rule)), None) else {
            return false;
        };
        for (v, _) in r.packet.0.drain(..) {
            let Ink::Rgba(color) = v.shapes()[0].ink else {
                unreachable!()
            };
            r.ops.push(Op {
                shape: v,
                state: State {
                    fill: Brush::Solid(color.to_be_bytes()),
                    ..Default::default()
                },
                image: None,
            });
        }
        self.resources.invalidate();
        r.compiled.take();
        r.ops.push(Op {
            shape,
            state,
            image,
        });
        true
    }
}
pub(super) fn replay(ops: &[Op], dst: &mut Pixmap) -> CanvasStats {
    if ops.is_empty() {
        return CanvasStats::default();
    }
    // The destination becomes the backing store immediately below.
    let mut c = Canvas2D::new(1, 1).unwrap();
    core::mem::swap(&mut c.pixels, dst);
    for op in ops {
        c.state = op.state.clone();
        let s = &op.shape.shapes()[0];
        if let Some(image) = &op.image {
            let _ = c.image_layer(&s.path, image, c.state.transform);
        } else {
            c.paint_path(Some(s.path.clone()), s.rule, false)
        }
    }
    core::mem::swap(&mut c.pixels, dst);
    c.stats()
}
#[allow(dead_code)]
pub(in crate::ui) struct Program {
    pub id: u64,
    pub size: [u32; 2],
    pub count: usize,
    pub saved_image_bytes: usize,
    pub width: usize,
    pub bytes: Arc<Vec<u8>>,
    ops: Vec<Op>,
}
fn normalized(c: Rgba) -> Box4 {
    c.map(|v| v as f32 / 255.)
}
fn blend(b: BlendMode) -> f32 {
    use BlendMode::*;
    [
        SourceOver,
        SourceIn,
        SourceOut,
        SourceAtop,
        DestinationOver,
        DestinationIn,
        DestinationOut,
        DestinationAtop,
        Plus,
        Source,
        Xor,
        Multiply,
        Screen,
        Overlay,
        Darken,
        Lighten,
        ColorDodge,
        ColorBurn,
        HardLight,
        SoftLight,
        Difference,
        Exclusion,
        Hue,
        Saturation,
        Color,
        Luminosity,
        Clear,
        Destination,
        Modulate,
    ]
    .iter()
    .position(|v| *v == b)
    .unwrap() as f32
}
fn geometry(data: &mut Vec<Box4>, v: &Vector) -> Option<()> {
    let s = v.shapes().first()?;
    if s.edges.len() > 1024 {
        return None;
    }
    let b = s.path.bounds();
    data.push([
        s.edges.len() as f32,
        if s.rule == FillRule::EvenOdd { 1. } else { 0. },
        0.,
        0.,
    ]);
    data.push([b.left(), b.top(), b.right(), b.bottom()]);
    data.extend_from_slice(&s.edges);
    Some(())
}
#[derive(Default)]
struct Images {
    offsets: std::collections::HashMap<usize, usize>,
    saved: usize,
    failure: Option<CanvasFallback>,
}
fn pack(data: &mut Vec<Box4>, op: &Op, images: &mut Images) -> Option<()> {
    let state = &op.state;
    if state.clip_paths.len() > 8 || state.filters.len() > 8 || !state.alpha.is_finite() {
        return None;
    }
    let start = data.len();
    let mut header = [[0.; 4]; 10];
    data.resize(start + 10, [0.; 4]);
    let mut transform = state.transform;
    header[0][2] = state.alpha.clamp(0., 1.);
    header[0][3] = blend(state.composite);
    let mut bitmap = op.image.as_ref();
    let mut tile = 0.;
    if bitmap.is_none() {
        match &state.fill {
            Brush::Solid(c) => header[3] = normalized(*c),
            Brush::Gradient(g) => {
                if g.stops.len() > 128 {
                    return None;
                }
                match g.geometry {
                    Geometry::Linear([x, y], [u, v]) => {
                        header[0][1] = 1.;
                        header[3] = [x, y, u, v]
                    }
                    Geometry::Radial([x, y], a, [u, v], b) => {
                        header[0][1] = 2.;
                        header[3] = [x, y, u, v];
                        header[4] = [a, b, 0., 0.]
                    }
                    Geometry::Conic([x, y], angle) => {
                        header[0][1] = 3.;
                        header[3] = [x, y, angle, 0.]
                    }
                }
                header[5] = [data.len() as f32, g.stops.len() as f32, 0., 0.];
                for (x, c) in &g.stops {
                    data.push([*x, 0., 0., 0.]);
                    data.push(normalized(*c))
                }
            }
            Brush::Pattern(img, repeat, m) => {
                bitmap = Some(img);
                transform = transform.pre_concat(*m);
                tile = match repeat {
                    Repeat::Both => 1.,
                    Repeat::X => 2.,
                    Repeat::Y => 3.,
                    Repeat::None => 4.,
                };
            }
        }
    }
    let inv = transform.invert()?;
    if !inv.is_finite() {
        return None;
    }
    header[1] = [
        inv.sx,
        inv.kx,
        inv.tx,
        if state.smoothing { 1. } else { 0. },
    ];
    header[2] = [inv.ky, inv.sy, inv.ty, tile];
    if let Some(img) = bitmap {
        let Source::Bitmap(p) = img.0.as_ref() else {
            images.failure = Some(CanvasFallback::UnsupportedImage);
            return None;
        };
        if p.data().len() > 1024 * 1024 {
            images.failure = Some(CanvasFallback::ImageLimit);
            return None;
        }
        header[0][1] = 4.;
        // The operations own these immutable sources throughout packing.
        // Only the bytes are shared. Each placement retains its own header.
        let id = Arc::as_ptr(&img.0) as usize;
        let offset = if let Some(&offset) = images.offsets.get(&id) {
            images.saved += p.data().len();
            offset
        } else {
            let offset = data.len();
            images.offsets.insert(id, offset);
            for bytes in p.data().chunks(16) {
                let mut raw = [0; 16];
                raw[..bytes.len()].copy_from_slice(bytes);
                data.push(core::array::from_fn(|i| {
                    f32::from_le_bytes(raw[i * 4..i * 4 + 4].try_into().unwrap())
                }))
            }
            offset
        };
        header[3] = [offset as f32, p.width() as f32, p.height() as f32, 0.];
    }
    header[6][0] = data.len() as f32;
    geometry(data, &op.shape)?;
    header[6][1] = data.len() as f32;
    header[6][2] = state.clip_paths.len() as f32;
    for (p, rule) in &state.clip_paths {
        let v = Vector::path(p.clone()?, Some((Ink::Rgb(0), *rule)), None).ok()?;
        geometry(data, &v)?;
    }
    header[7][0] = data.len() as f32;
    header[7][2] = -1.;
    let mut spatial = false;
    for fx in state
        .filters
        .iter()
        .chain(state.shadow.map(|(p, r, c)| Effect::Shadow(p, r, c)).iter())
    {
        if spatial {
            return None;
        }
        match fx {
            Effect::ColorMatrix(m) => {
                if !m.iter().all(|v| v.is_finite()) {
                    return None;
                }
                header[6][3] += 1.;
                for row in m.as_chunks::<5>().0 {
                    data.push([row[0], row[1], row[2], row[3]])
                }
                data.push([m[4], m[9], m[14], m[19]])
            }
            Effect::Blur(r) if (0.0..=4.).contains(r) => {
                header[7][1] = r.floor();
                spatial = true
            }
            Effect::Shadow([x, y], r, ink)
                if (0.0..=4.).contains(r) && x.is_finite() && y.is_finite() =>
            {
                header[7][2] = r.floor();
                header[8] = [x.round(), y.round(), 0., 0.];
                let c = paint::solid(*ink, state.accent);
                header[9] =
                    normalized([(c >> 16) as u8, (c >> 8) as u8, c as u8, paint::alpha(*ink)]);
                spatial = true
            }
            _ => return None,
        }
    }
    if spatial && op.shape.shapes()[0].edges.len() > 32 {
        return None;
    }
    header[0][0] = data.len() as f32;
    data[start..start + 10].copy_from_slice(&header);
    Some(())
}
impl Program {
    // Immutable operation shapes survive append-only recording. Geometry is in
    // backing coordinates. Non-local effects and destination blends repaint fully.
    pub(super) fn appended_damage(&self, previous: &Self, node: &Node, scale: f32) -> Option<Rect> {
        if self.size != previous.size
            || self.count <= previous.count
            || !self
                .ops
                .iter()
                .zip(&previous.ops)
                .all(|(a, b)| a.shape == b.shape)
        {
            return None;
        }
        let mut area: Option<Rect> = None;
        for op in &self.ops[previous.count..] {
            if op.state.composite != BlendMode::SourceOver
                || !op.state.filters.is_empty()
                || op.state.shadow.is_some()
            {
                return None;
            }
            for shape in op.shape.shapes() {
                let r =
                    shape.screen_bounds(node, scale, Matrix::from_scale(1. / scale, 1. / scale))?;
                let [l, t, r, b] = r.edges();
                let rect = Rect::new(
                    l.saturating_sub(1),
                    t.saturating_sub(1),
                    r.saturating_add(1),
                    b.saturating_add(1),
                )?;
                area = Some(area.map_or(rect, |v| v.bounding_box(rect)));
            }
        }
        area
    }

    pub(super) fn build(ops: &[Op], size: [u32; 2]) -> Result<Self, CanvasFallback> {
        let mut images = Images::default();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut data = Vec::new();
        for op in ops {
            pack(&mut data, op, &mut images).ok_or_else(|| {
                images
                    .failure
                    .unwrap_or(CanvasFallback::UnsupportedOperation)
            })?;
            if data.len() > 131072 {
                return Err(CanvasFallback::ProgramLimit);
            }
        }
        let width = (data.len() * 4).min(1024);
        let mut bytes: Vec<u8> = data
            .iter()
            .flatten()
            .flat_map(|n| n.to_le_bytes())
            .collect();
        bytes.resize(bytes.len().div_ceil(width * 4) * width * 4, 0);
        Ok(Self {
            saved_image_bytes: images.saved,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            size,
            count: ops.len(),
            width,
            bytes: Arc::new(bytes),
            ops: ops.to_vec(),
        })
    }
    pub(in crate::ui) fn paint(&self, dst: &mut Pixmap) {
        if self.size == [dst.width(), dst.height()] {
            replay(&self.ops, dst);
            return;
        }
        // Resized hosts must not reuse backing-space masks at a different stride.
        let mut tmp = Pixmap::new(self.size[0], self.size[1]).unwrap();
        replay(&self.ops, &mut tmp);
        dst.draw_pixmap(
            0,
            0,
            tmp.as_ref(),
            &sk::PixmapPaint::default(),
            Matrix::identity(),
            None,
        );
    }
}
