//! Bounded isolated paint batches. The GPU reads little-endian vec4 records
//! from the existing RGBA atlas. Offsets are in records, not individual texels.
use super::super::*;
use canvas::{Brush, CanvasFallback, CanvasStats, FillRule, Repeat, State, brush::Geometry};
use resvg::tiny_skia as sk;
type Box4 = [f32; 4];
type Rgba = [u8; 4];
#[derive(Clone)]
pub(in crate::ui) struct Op {
    pub(in crate::ui) strike: Option<Arc<coverage::StrikeRun>>,
    pub(in crate::ui) boundary: Option<primitives::Boundary>,
    pub(in crate::ui) shape: Vector,
    pub(in crate::ui) state: State,
    pub(in crate::ui) image: Option<Image>,
}
pub(in crate::ui) fn replay(ops: &[Op], dst: &mut Pixmap) -> CanvasStats {
    if ops.is_empty() {
        return CanvasStats::default();
    }
    // The destination becomes the backing store immediately below.
    let mut c = Canvas2D::new(1, 1).unwrap();
    core::mem::swap(&mut c.pixels, dst);
    for op in ops {
        c.state = op.state.clone();
        let s = &op.shape.shapes()[0];
        if let Some(strike) = &op.strike {
            strike.paint(&mut c.pixels)
        } else if let Some(image) = &op.image {
            let _ = c.image_layer(&s.path, image, c.state.transform);
        } else {
            c.paint_boundary(Some(s.path.clone()), s.rule, false, op.boundary)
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
    if let Some(rect) = primitives::effects::axis_rect(&s.path)
        && rect.iter().any(|x| x.fract() != 0.)
    {
        data.push([8., 0., 0., 2.]);
        data.push(rect);
        data.extend(primitives::strips::rect_planes(rect));
        return Some(());
    }
    data.push([
        s.edges.len() as f32,
        if s.rule == FillRule::EvenOdd { 1. } else { 0. },
        0.,
        if primitives::effects::axis_rect(&s.path).is_some() {
            1.
        } else {
            0.
        },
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
            Brush::Solid(c) => {
                header[3] = normalized(*c);
                header[4] = normalized(primitives::analytic::rect_source(*c, state.alpha));
            }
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
                header[5] = [
                    data.len() as f32,
                    g.stops.len() as f32,
                    if g.dither { 1. } else { 0. },
                    0.,
                ];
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
    if let Some(strike) = &op.strike {
        strike.pack(data)
    } else if let Some(boundary) = op.boundary {
        data.push([0., 0., 1., 0.]);
        data.extend(boundary.records());
    } else {
        geometry(data, &op.shape)?;
    }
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
            Effect::ComponentTransfer(s, b)
                if s.iter().chain(b).all(|x| x.is_finite()) && b[3] <= 0. =>
            {
                header[7][3] += (1u32 << header[6][3] as u32) as f32;
                header[6][3] += 1.;
                data.extend([*s, *b, [0.; 4], [0.; 4], [0.; 4]]);
            }
            Effect::GaussianBlur(s) if *s > 0. && *s <= 4. => {
                header[7][1] = *s;
                header[8][2] = data.len() as f32;
                let kernel = primitives::effects::gaussian_kernel(*s);
                header[8][3] = (kernel.len() / 2) as f32;
                data.extend(kernel.iter().copied().map(|w| [w, 0., 0., 0.]));
                spatial = true;
            }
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
                if (0.0..=256.).contains(r) && x.is_finite() && y.is_finite() =>
            {
                header[7][2] = r.floor();
                header[8] = [x.round(), y.round(), 0., 0.];
                if *r > 0. {
                    let sigma = 0.5 * r;
                    header[7][2] = sigma;
                    header[8][2] = data.len() as f32;
                    if (state.filters.is_empty()
                        || matches!(state.filters.as_slice(), [Effect::Shadow(..)]))
                        && state.alpha == 1.
                        && op.image.is_none()
                        && matches!(state.fill, Brush::Solid([_, _, _, 255]))
                        && primitives::effects::axis_rect(&op.shape.shapes()[0].path).is_some()
                    {
                        let table = primitives::effects::integral(sigma);
                        header[8] = [*x, *y, data.len() as f32, -(table.len() as f32)];
                        data.extend(table.iter().copied().map(|v| [v, 0., 0., 0.]));
                    } else {
                        // Integral rectangles have constant shader cost. General
                        // shadows must still respect the convolution budget.
                        if *r > 4. {
                            return None;
                        }
                        let kernel = primitives::effects::gaussian_kernel(sigma);
                        header[8][3] = (kernel.len() / 2) as f32;
                        data.extend(kernel.iter().copied().map(|w| [w, 0., 0., 0.]));
                    }
                }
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
    /// Count bitmap sampling and vector glyph runs separately from path commands.
    pub(in crate::ui) fn sources(&self) -> [usize; 2] {
        let mut counts = [0; 2];
        for op in &self.ops {
            counts[0] +=
                usize::from(op.image.is_some() || matches!(op.state.fill, Brush::Pattern(..)));
            counts[1] += usize::from(op.strike.is_some());
        }
        counts
    }
    // Immutable operation shapes survive append-only recording. Geometry is in
    // backing coordinates. Non-local effects and destination blends repaint fully.
    pub(in crate::ui) fn appended_damage(
        &self,
        previous: &Self,
        node: &Node,
        scale: f32,
    ) -> Option<Rect> {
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

    pub(in crate::ui) fn build(ops: &[Op], size: [u32; 2]) -> Result<Self, CanvasFallback> {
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
