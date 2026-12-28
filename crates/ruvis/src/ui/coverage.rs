//! Device-space coverage for curved edges, rings and joined strokes.
pub(super) mod corner;
pub(super) mod rotated;
use std::{vec, vec::Vec};
use tiny_skia as sk;
type Point = [f32; 2];

/// SkAnalyticEdge uses 26.6 coordinates at fourfold precision, then
/// snaps device-space Y to quarter rows. Half-row ties go down the screen.
pub(super) fn analytic_endpoint([x, y]: Point) -> Point {
    [(x * 256.).trunc() / 256., (y * 4. + 0.5).floor() * 0.25]
}

#[test]
fn analytic_grid_keeps_horizontal_precision_at_row_ties() {
    assert_eq!(analytic_endpoint([1.0078125, 0.125]), [1.0078125, 0.25]);
    assert_eq!(analytic_endpoint([-1.007, -0.125]), [-257. / 256., 0.]);
    assert_eq!(analytic_endpoint([1.007, -0.126]), [257. / 256., -0.25]);
}

/// Split at the vertical extremum before walking each edge top to bottom.
/// The subdivision depth follows SkAnalyticEdge's fixed-point chord error.
fn quadratic_spans(a: Point, b: Point, c: Point, mut emit: impl FnMut(&[Point], bool)) {
    let mut span = |mut start: Point, control: Point, mut end: Point| {
        let reversed = start[1] > end[1];
        if reversed {
            core::mem::swap(&mut start, &mut end);
        }
        let fixed = |p: Point| p.map(|v| (v * 256.).trunc() / 256.);
        let (p, q, r) = (fixed(start), fixed(control), fixed(end));
        let [dx, dy] = [0, 1].map(|i| ((2. * q[i] - p[i] - r[i]) * 64.).floor().abs() as u32);
        // Convert the midpoint deviation to eighths of a device pixel.
        // Each subdivision quarters the deviation, with 2..64 segments per span.
        let error = (dx.max(dy).saturating_add(dx.min(dy) / 2 + 16)) >> 5;
        let n = 1usize << ((32 - error.leading_zeros()) / 2).clamp(1, 6);
        let first = analytic_endpoint(start);
        let last = analytic_endpoint(end);
        let bias = first[1] - p[1];
        let mut points = [[0.; 2]; 65];
        let mut previous = first;
        points[0] = first;
        points[n] = last;
        for i in 1..n {
            let t = i as f32 / n as f32;
            let u = 1. - t;
            let [x, y] = [0, 1].map(|j| u * u * p[j] + 2. * u * t * q[j] + t * t * r[j]);
            let y = y + bias;
            let [prev_x, prev_y] = points[i - 1];
            // Long steep steps snap to whole rows. Project the intersection
            // along the current edge to preserve the crossing position.
            let step = y - previous[1];
            let steep = step >= 2. && step * 64. > (x - previous[0]).abs() && y > prev_y;
            previous = [x, y];
            let scale = if steep { 1. } else { 4. };
            let row = ((y * scale + 0.5).floor() / scale).clamp(prev_y, last[1]);
            let x = if steep {
                x + (row - y) * (x - prev_x) / (y - prev_y)
            } else {
                x
            };
            // SkAnalyticQuadraticEdge::updateQuadratic advances the curve
            // on a zero-height step, but retains the last accepted edge
            // origin until the next nonempty segment.
            points[i] = if row == prev_y {
                points[i - 1]
            } else {
                [x, row]
            };
        }
        emit(&points[..=n], reversed);
    };
    if b[1] < a[1].min(c[1]) || b[1] > a[1].max(c[1]) {
        let t = (a[1] - b[1]) / (a[1] - 2. * b[1] + c[1]);
        let mix = |l: Point, r: Point| [0, 1].map(|j| l[j] + t * (r[j] - l[j]));
        let (mut l, mut r) = (mix(a, b), mix(b, c));
        let mid = mix(l, r);
        l[1] = mid[1];
        r[1] = mid[1];
        span(a, l, mid);
        span(mid, r, c);
    } else {
        span(a, b, c);
    }
}

fn arc_parts(r: f32) -> usize {
    let mut count = 1;
    let mut error = r * std::f32::consts::SQRT_2 * (std::f32::consts::SQRT_2 - 1.)
        / (4. * (std::f32::consts::SQRT_2 + 1.));
    while error > 0.25 && count < 32 {
        count *= 2;
        error *= 0.25;
    }
    count
}

/// Quarter arc of a rounded padding clip. Walk the inner edge in
/// scanline order, integrating its chords over the pixel footprint.
pub(super) struct PaddingArc(Vec<Point>);
impl PaddingArc {
    pub(super) fn new(r: f32) -> Self {
        let count = arc_parts(r);
        let step = std::f32::consts::FRAC_PI_2 / count as f32;
        let mut points = vec![[0., 0.]];
        for i in 0..count {
            let a = i as f32 * step;
            let point = |v: f32| [r * v.sin(), r * (1. - v.cos())];
            let start = point(a);
            let len = r * (step / 2.).tan();
            let control = [start[0] + len * a.cos(), start[1] + len * a.sin()];
            analytic_quad(start, control, point(a + step), |p| points.push(p));
        }
        Self(points)
    }
    pub(super) fn sample(&self, x: f32, y: f32) -> f32 {
        let top = y - 0.5;
        let first = self.0.partition_point(|p| p[1] <= top).saturating_sub(1);
        let mut area = 0.;
        for pair in self.0[first..].windows(2) {
            let [a, b] = pair[0];
            let [c, d] = pair[1];
            if b >= top + 1. {
                break;
            }
            let lo = b.max(top);
            let hi = d.min(top + 1.);
            if hi <= lo {
                continue;
            }
            let width = |v: f32| a + (c - a) * (v - b) / (d - b) - x + 0.5;
            let (l, h) = (width(lo), width(hi));
            let integral = |z: f32| {
                if z > 1. {
                    z - 0.5
                } else {
                    0.5 * z.max(0.).powi(2)
                }
            };
            let mean = if h <= l {
                l.clamp(0., 1.)
            } else {
                (integral(h) - integral(l)) / (h - l)
            };
            area += (hi - lo) * mean;
        }
        area.clamp(0., 1.)
    }
}

pub(super) fn analytic_quad(a: Point, b: Point, c: Point, mut emit: impl FnMut(Point)) {
    quadratic_spans(a, b, c, |span, rev| {
        for i in 1..span.len() {
            emit(span[if rev { span.len() - 1 - i } else { i }]);
        }
    });
}
#[test]
fn quadratic_scan_skips_collapsed_rows_without_moving_the_edge() {
    let mut points = Vec::new();
    analytic_quad([0., 0.], [1., 0.], [2., 0.25], |p| points.push(p));
    assert_eq!(points, [[0., 0.], [2., 0.25]]);
}

#[test]
fn quadratic_scan_preserves_extrema_and_winding() {
    let walk = |a, b, c| {
        let mut points = std::vec![analytic_endpoint(a)];
        analytic_quad(a, b, c, |p| points.push(p));
        points
    };
    let a = [-2., 1.];
    let b = [2., -3.];
    let c = [6., 1.];
    let forward = walk(a, b, c);
    let mut reverse = walk(c, b, a);
    reverse.reverse();
    assert_eq!(forward, reverse);
    assert!(forward.contains(&[2., -1.]));
    assert!(forward.iter().all(|p| (p[1] * 4.).fract() == 0.));
    assert_eq!(
        walk([0., 0.], [1., 4.], [2., 8.]),
        [[0., 0.], [1., 4.], [2., 8.]]
    );
}

/// Scan a closed outline on the strike sample grid using nonzero winding.
/// Intersections are evaluated on the original quadratics, without flattening.
/// Return None before writing the mask for unsupported or oversized outlines.
pub(super) fn scan_strike(
    path: &sk::Path,
    mask: &mut sk::Mask,
    transform: sk::Transform,
) -> Option<()> {
    let stride = mask.width() as usize;
    strike_spans(
        path,
        transform,
        stride,
        mask.height() as usize,
        |y, l, r| {
            mask.data_mut()[y * stride + l..y * stride + r].fill(255);
        },
    )
}

// Retain subscanline intervals, not glyph images. Both raster backends
// integrate these intervals over three overlapping six-sample windows.
// SkScalerContext.cpp LCD reconstruction (see LICENSE-Skia).
const RED: [u32; 12] = [3, 11, 28, 51, 64, 57, 36, 16, 5, 1, 0, 0];
const GREEN: [u32; 12] = [0, 2, 8, 22, 43, 61, 61, 43, 22, 8, 2, 0];
fn fir(k: usize) -> [u32; 3] {
    [RED[k], GREEN[k], RED[11 - k]]
}

mod trapezoid;
use trapezoid::Segment;
fn stroke_edges(path: &sk::Path, left: i32, top: i32, rows: &mut [Vec<[i32; 3]>]) -> Option<()> {
    use sk::PathSegment::*;
    let mut edges = Vec::new();
    let mut start = [0.; 2];
    let device = |p: sk::Point| [4. * (p.x - left as f32), p.y - top as f32];
    let mut prev = [0.; 2];
    for seg in path.segments() {
        let [x, y] = analytic_endpoint(prev);
        prev = match seg {
            MoveTo(p) => {
                start = device(p);
                start
            }
            LineTo(p) => {
                let [u, v] = analytic_endpoint(device(p));
                edges.push(([x, y, u, v], Segment::Line));
                device(p)
            }
            Close => {
                let [u, v] = analytic_endpoint(start);
                edges.push(([x, y, u, v], Segment::Line));
                start
            }
            QuadTo(a, b) => {
                quadratic_spans(prev, device(a), device(b), |points, reversed| {
                    let mut first = true;
                    for pair in points.windows(2) {
                        let [[x, y], [u, v]] = [pair[0], pair[1]];
                        if v == y {
                            continue;
                        }
                        let kind = if first {
                            Segment::QuadStart
                        } else {
                            Segment::QuadNext
                        };
                        edges.push((if reversed { [u, v, x, y] } else { [x, y, u, v] }, kind));
                        first = false;
                    }
                });
                device(b)
            }
            CubicTo(a, b, p) => {
                let point = |[x, y]: Point| sk::Point::from_xy(x, y);
                let mut lines = Vec::new();
                super::vector::flatten(
                    &mut lines,
                    [[x, y], device(a), device(b), analytic_endpoint(device(p))].map(point),
                    0,
                )
                .ok()?;
                edges.extend(lines.into_iter().map(|line| (line, Segment::Line)));
                device(p)
            }
        };
        if edges.len() > 8192 {
            return None;
        }
    }
    // Skia MaskAdditiveBlitter::CanHandleRect uses aligned storage
    // for small masks and switches to run accumulation for larger ink.
    let bounds = path.bounds();
    let width = ((bounds.right() * 4.).ceil() - (bounds.left() * 4.).floor()) as u32;
    let height = (bounds.bottom().ceil() - bounds.top().floor()) as u32;
    let runs = width > 32 || width.next_multiple_of(4) * height > 1024;
    trapezoid::scan(&edges, runs, rows)
}
pub(super) struct Strike {
    stroke: bool,
    origin: [i32; 2],
    width: i32,
    rows: Vec<Vec<[i32; 3]>>,
    transfer: &'static [u8; 256],
    color: sk::PremultipliedColorU8,
}
impl Strike {
    pub(super) fn new(path: &sk::Path, [r, g, b, a]: [u8; 4], stroke: bool) -> Option<Self> {
        let rect = path.bounds().round_out()?;
        let left = rect.left().checked_sub(1)?;
        let top = rect.top();
        let width = rect.width().checked_add(2)?;
        let height = rect.height();
        if width > 4096 || height > 512 || width * height > 262144 || a != 255 {
            return None;
        }
        let mut rows = vec![Vec::new(); height as usize];
        if stroke {
            stroke_edges(path, left, top, &mut rows)?;
            if rows
                .iter()
                .flatten()
                .any(|e| e[0] < 0 || e[1] > 4 * width as i32)
            {
                return None;
            }
        } else {
            let transform =
                sk::Transform::from_row(6., 0., 0., 5., -(left as f32) * 6., -(top as f32) * 5.);
            strike_spans(
                path,
                transform,
                width as usize * 6,
                height as usize * 5,
                |y, l, r| {
                    if l < r {
                        rows[y / 5].push([l as i32, r as i32, [4, 9, 10, 9, 4][y % 5]])
                    }
                },
            )?;
        }
        // Bound the fragment loop and CPU work for unusually dense paths.
        if rows.iter().any(|row| row.len() > 512) {
            return None;
        }
        Some(Self {
            stroke,
            origin: [left, top],
            width: width as i32,
            rows,
            transfer: super::text::mask_transfer([r, g, b]),
            color: sk::PremultipliedColorU8::from_rgba(r, g, b, a)?,
        })
    }
    pub(super) fn paint(&self, dst: &mut sk::Pixmap) {
        let [left, top] = self.origin;
        let stride = dst.width() as usize;
        let height = dst.height() as i64;
        self.samples(|x, y, raw| {
            let x = left as i64 + x as i64;
            let y = top as i64 + y as i64;
            if (0..height).contains(&y) && (0..stride as i64).contains(&x) {
                let pixel = &mut dst.pixels_mut()[y as usize * stride + x as usize];
                *pixel =
                    super::paint::source_over_a8(*pixel, self.color, self.transfer[raw as usize]);
            }
        });
    }
    pub(super) fn linear_mask(&self) -> (Vec<u8>, [i32; 2], u32, u32) {
        let mut data = Vec::with_capacity(self.width as usize * self.rows.len());
        self.samples(|_, _, v| data.push(v));
        (data, self.origin, self.width as u32, self.rows.len() as u32)
    }
    fn samples(&self, mut emit: impl FnMut(usize, usize, u8)) {
        let mut weights = vec![[0; 3]; self.width as usize];
        let mut deltas = if self.stroke {
            vec![0; self.width as usize * 4 + 1]
        } else {
            Vec::new()
        };
        for (y, row) in self.rows.iter().enumerate() {
            weights.fill([0; 3]);
            if self.stroke {
                deltas.fill(0);
                for &[l, r, a] in row {
                    deltas[l as usize] += a;
                    deltas[r as usize] -= a;
                }
                let mut sum = 0i32;
                for (i, &v) in deltas.iter().enumerate() {
                    sum += v;
                    let sample = sum.min(255);
                    for x in (i / 4).saturating_sub(1)..(i / 4 + 2).min(weights.len()) {
                        let k = i + 4 - 4 * x;
                        for (c, w) in weights[x].iter_mut().zip(fir(k)) {
                            *c += sample * w as i32;
                        }
                    }
                }
            } else {
                for &[l, r, w] in row {
                    for x in (l - 2).max(0) / 6..((r + 7) / 6).min(self.width) {
                        for (v, start) in
                            weights[x as usize]
                                .iter_mut()
                                .zip([6 * x - 2, 6 * x, 6 * x + 2])
                        {
                            *v += (r.min(start + 6) - l.max(start)).max(0) * w;
                        }
                    }
                }
            }
            for (x, channels) in weights.iter().enumerate() {
                let raw = channels
                    .iter()
                    .map(|v| {
                        if self.stroke {
                            (v >> 8).min(255)
                        } else {
                            (v * 255 + 108) / 216
                        }
                    })
                    .sum::<i32>()
                    / 3;
                emit(x, y, raw as u8);
            }
        }
    }
}
// Transfer and composite each glyph independently, including where
// adjacent filter windows overlap. Only the filter and LUT are shared.
#[derive(Default)]
pub(super) struct StrikeRun {
    glyphs: Vec<Strike>,
    area: usize,
}
impl StrikeRun {
    pub(super) fn push(
        &mut self,
        path: &sk::Path,
        offset: [i32; 2],
        color: [u8; 4],
        stroke: bool,
    ) -> Option<()> {
        let mut glyph = Strike::new(path, color, stroke)?;
        self.area = self
            .area
            .checked_add(glyph.width as usize * glyph.rows.len())?;
        if self.area > 262144 {
            return None;
        }
        for (v, d) in glyph.origin.iter_mut().zip(offset) {
            *v = v.checked_add(d)?;
        }
        self.glyphs.push(glyph);
        Some(())
    }
    pub(super) fn paint(&self, dst: &mut sk::Pixmap) {
        for glyph in &self.glyphs {
            glyph.paint(dst);
        }
    }
    pub(super) fn pack(&self, data: &mut Vec<[f32; 4]>) {
        let first = &self.glyphs[0];
        data.push([
            self.glyphs.len() as f32,
            0.,
            -1.,
            if first.stroke { -1. } else { 1. },
        ]);
        data.extend(
            first
                .transfer
                .as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| core::array::from_fn(|i| chunk[i] as f32 / 255.)),
        );
        if first.stroke {
            data.extend((0..12).map(|i| {
                let [r, g, b] = fir(i);
                [r as f32, g as f32, b as f32, 0.]
            }));
        }
        let boxes = data.len();
        data.resize(boxes + 2 * self.glyphs.len(), [0.; 4]);
        for (i, glyph) in self.glyphs.iter().enumerate() {
            let [x, y] = glyph.origin;
            data[boxes + 2 * i] = [
                x as f32,
                y as f32,
                glyph.width as f32,
                glyph.rows.len() as f32,
            ];
            data[boxes + 2 * i + 1][0] = data.len() as f32;
            let index = data.len();
            data.resize(index + glyph.rows.len(), [0.; 4]);
            for (y, row) in glyph.rows.iter().enumerate() {
                data[index + y] = [data.len() as f32, row.len() as f32, 0., 0.];
                data.extend(
                    row.iter()
                        .map(|&[l, r, w]| [l as f32, r as f32, w as f32, 0.]),
                );
            }
        }
    }
}
fn strike_spans(
    path: &sk::Path,
    transform: sk::Transform,
    stride: usize,
    height: usize,
    mut emit: impl FnMut(usize, usize, usize),
) -> Option<()> {
    let path = path.clone().transform(transform)?;
    if stride > 262144 || height > 262144 {
        return None;
    }
    let mut out = Vec::new();
    scan_axis(&path, stride, height, false, &mut out)?;
    // Native symmetric strikes also preserve thin strokes that fit
    // between row centres. Scan along the orthogonal axis for these
    // dropouts, then union the intervals before weighting each sample.
    scan_axis(
        &path.transform(sk::Transform::from_row(0., 1., 1., 0., 0., 0.))?,
        height,
        stride,
        true,
        &mut out,
    )?;
    out.sort_unstable();
    let mut end = 0;
    let mut prev = 0;
    for (y, l, r) in out {
        if prev != y {
            end = 0;
            prev = y;
        }
        if r > end {
            emit(y, l.max(end), r);
            end = r;
        }
    }
    Some(())
}
// DirectWrite symmetric scan probes show a precision change at a
// 1024-unit chord in the 26.6 sample grid. Quantize in local sample
// coordinates only after deciding which rows the original curve crosses.
fn quadratic_crossing(p: sk::Point, b: sk::Point, r: sk::Point, row: f32) -> f32 {
    let span = (r.x - p.x).abs().max(r.y - p.y);
    // Truncate implicit midpoints at the native precision first.
    // On the coarser grid retain the chord extent by rounding its
    // greater endpoint up on each axis. The control stays truncated.
    let native = |v: sk::Point| sk::Point::from_xy((v.x * 64.).floor(), (v.y * 64.).floor());
    let [p, b, r] = [p, b, r].map(native);
    let step = if span >= 16. { 2. } else { 1. };
    let coord = |value: f32, other: f32| {
        let scaled = value / step;
        (if value > other {
            scaled.ceil()
        } else {
            scaled.floor()
        }) * (step / 64.)
    };
    let endpoint =
        |a: sk::Point, z: sk::Point| sk::Point::from_xy(coord(a.x, z.x), coord(a.y, z.y));
    let (p, b, r) = (endpoint(p, r), endpoint(b, b), endpoint(r, p));
    if row <= p.y {
        return p.x;
    }
    if row >= r.y {
        return r.x;
    }
    // Rationalized root also handles a vanishing quadratic Y term.
    let h = row - p.y;
    let dy = b.y - p.y;
    let t = h / (dy + (dy * dy + h * (r.y - 2. * b.y + p.y)).max(0.).sqrt());
    let u = 1. - t;
    u * u * p.x + 2. * u * t * b.x + t * t * r.x
}
fn scan_axis(
    path: &sk::Path,
    stride: usize,
    height: usize,
    vertical: bool,
    out: &mut Vec<(usize, usize, usize)>,
) -> Option<()> {
    use sk::PathSegment::*;
    let mut rows = vec![Vec::<(f32, i32, bool)>::new(); height];
    // Limit crossing storage for complex fonts. Fall back to the path rasterizer.
    let mut remaining = 262144usize;
    let mut edge = |mut p: sk::Point, q: Option<sk::Point>, mut r: sk::Point| -> Option<()> {
        let winding = if p.y > r.y {
            core::mem::swap(&mut p, &mut r);
            -1
        } else {
            1
        };
        // The glyph is y-up before the device transform. A sample on its
        // upper edge belongs to the shape, one on its lower edge does not.
        let top = if vertical {
            p.y.round() as usize
        } else {
            (p.y - 0.5).ceil() as usize
        };
        let bottom = if vertical {
            r.y.round() as usize
        } else {
            (r.y - 0.5).ceil() as usize
        };
        remaining = remaining.checked_sub(bottom - top)?;
        for (y, row) in rows.iter_mut().enumerate().take(bottom).skip(top) {
            let h = y as f32 + 0.5 - p.y;
            let x = if h == 0. {
                p.x
            } else if let Some(b) = q {
                quadratic_crossing(p, b, r, y as f32 + 0.5)
            } else {
                p.x + h * (r.x - p.x) / (r.y - p.y)
            };
            row.push((x, winding, vertical && r.y == y as f32 + 0.5));
        }
        Some(())
    };
    let mut p = sk::Point::from_xy(0., 0.);
    let mut start = p;
    for seg in path.segments() {
        p = match seg {
            MoveTo(a) => {
                start = a;
                a
            }
            LineTo(a) => {
                edge(p, None, a)?;
                a
            }
            QuadTo(q, r) => {
                if q.y < p.y.min(r.y) || q.y > p.y.max(r.y) {
                    let t = (p.y - q.y) / (p.y - 2. * q.y + r.y);
                    let t = sk::Point::from_xy(t, t);
                    let a = p + (q - p) * t;
                    let b = q + (r - q) * t;
                    let c = a + (b - a) * t;
                    edge(p, Some(a), c)?;
                    edge(c, Some(b), r)?;
                } else {
                    edge(p, Some(q), r)?;
                }
                r
            }
            CubicTo(..) => return None,
            Close => {
                edge(p, None, start)?;
                start
            }
        };
    }
    for (y, row) in rows.iter_mut().enumerate() {
        row.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let (mut last, mut w) = (0f32, 0);
        let mut at_tip = false;
        for &(x, dir, tip) in row.iter() {
            if w == 0 {
                last = x;
                at_tip = tip;
            }
            w += dir;
            if w == 0 && (x > last || (at_tip && tip)) {
                let bin = |v: f32| {
                    if vertical {
                        (v - 0.5).ceil() as usize
                    } else {
                        v.round() as usize
                    }
                };
                let l = bin(last);
                let r = bin(x);
                if l == r {
                    // The last interior sample cell excludes the far boundary.
                    let pix = (x.ceil() as usize).saturating_sub(1);
                    if pix < stride && x > 0. && last < stride as f32 {
                        if vertical {
                            out.push((pix, y, y + 1))
                        } else {
                            out.push((y, pix, pix + 1))
                        }
                    }
                } else if !vertical {
                    out.push((y, l.min(stride), r.min(stride)))
                }
            }
        }
    }
    Some(())
}

#[test]
fn symmetric_quadratic_precision_changes_at_long_chords() {
    // Native DirectWrite readback, 2048 units/em at 32 px. Increasing
    // the endpoint by one design unit moves the first row by one sample.
    for (span, end) in [(170., 14), (171., 15)] {
        let mut b = sk::PathBuilder::new();
        b.move_to(88., 1.);
        b.quad_to(198., 1., 88. + span, 53.);
        b.line_to(88., 53.);
        b.close();
        let mut mask = sk::Mask::new(32, 6).unwrap();
        scan_strike(
            &b.finish().unwrap(),
            &mut mask,
            sk::Transform::from_scale(6. / 64., 5. / 64.),
        )
        .unwrap();
        assert_eq!(
            mask.data()[..32].iter().rposition(|&v| v != 0),
            Some(end - 1)
        );
    }
}

#[test]
fn strike_retains_a_tip_between_sample_rows() {
    // A rightmost column intersects the outline, but no row center
    // lands in its narrow tip. Reversing the contour preserves the stub.
    for reversed in [false, true] {
        let mut b = sk::PathBuilder::new();
        b.move_to(0., 0.);
        let mut points = [[3.75, 0.], [1., 3.], [0., 3.]];
        if reversed {
            points.reverse();
        }
        for [x, y] in points {
            b.line_to(x, y);
        }
        b.close();
        let mut mask = sk::Mask::new(4, 3).unwrap();
        scan_strike(&b.finish().unwrap(), &mut mask, sk::Transform::identity()).unwrap();
        assert_eq!(mask.data()[3], 255);
        assert_eq!(mask.data()[7], 0);
    }
}

#[test]
fn strike_quadratic_crossings_are_independent_of_winding() {
    for (start, end) in [(0., 8.), (8., 0.)] {
        let mut path = sk::PathBuilder::new();
        path.move_to(start, 4.);
        path.quad_to(4., -4., end, 4.);
        path.close();
        let mut mask = sk::Mask::new(8, 4).unwrap();
        scan_strike(
            &path.finish().unwrap(),
            &mut mask,
            sk::Transform::identity(),
        )
        .unwrap();
        // y=(x-4)^2/4. Evaluate at the four half-row sample ordinates.
        for (row, inset) in mask.data().as_chunks::<8>().0.iter().zip([3, 2, 1, 0]) {
            let expected: [u8; 8] = core::array::from_fn(|i| {
                if (inset..8 - inset).contains(&i) {
                    255
                } else {
                    0
                }
            });
            assert_eq!(*row, expected);
        }
    }
}

#[test]
fn strike_half_row_ties_and_cubic_fallback() {
    let mut mask = sk::Mask::new(2, 3).unwrap();
    let path = sk::PathBuilder::from_rect(sk::Rect::from_xywh(0., 0.5, 2., 2.).unwrap());
    scan_strike(&path, &mut mask, sk::Transform::identity()).unwrap();
    assert_eq!(mask.data(), &[255, 255, 255, 255, 0, 0]);

    let mut path = sk::PathBuilder::new();
    path.move_to(0., 0.);
    path.line_to(2., 3.);
    path.cubic_to(1., 3., 0., 1., 0., 0.);
    path.close();
    let mut blank = sk::Mask::new(2, 3).unwrap();
    assert!(
        scan_strike(
            &path.finish().unwrap(),
            &mut blank,
            sk::Transform::identity()
        )
        .is_none()
    );
    assert_eq!(blank.data(), &[0; 6]);
}

/// Integrate a binary 6x5 strike into grayscale coverage. A vertical edge
/// advances by sixths, while a horizontal edge gives 28, 92, 163, 227, 255
/// in a DirectWrite symmetric strike. The corresponding five row weights
/// sum to 36. Round each shifted RGB window before the A8 average.
pub(super) fn symmetric_a8(mask: &sk::Mask) -> Vec<u8> {
    let stride = mask.width() as usize;
    debug_assert!(stride.is_multiple_of(6) && mask.height().is_multiple_of(5));
    let mut pixels = Vec::with_capacity(mask.data().len() / 30);
    for band in mask.data().chunks_exact(stride * 5) {
        // Each subpixel spans two samples. Three consecutive subpixels
        // form a one-pixel window with transparent padding at both ends.
        let pairs = (0..stride).step_by(2).map(|x| {
            band.chunks_exact(stride)
                .zip([4, 9, 10, 9, 4])
                .map(|(row, w)| (u32::from(row[x]) + u32::from(row[x + 1])) * w)
                .sum::<u32>()
        });
        let mut pairs = pairs.chain(core::iter::once(0));
        let mut left = 0;
        let mut center = pairs.next().unwrap();
        for _ in 0..stride / 6 {
            let mut sum = 0;
            for _ in 0..3 {
                let right = pairs.next().unwrap();
                sum += (left + center + right + 108) / 216;
                left = center;
                center = right;
            }
            pixels.push((sum / 3) as u8);
        }
    }
    pixels
}

#[test]
fn symmetric_strike_edges() {
    let mut mask = sk::Mask::new(30, 5).unwrap();
    for (i, level) in [28, 92, 163, 227, 255].into_iter().enumerate() {
        mask.data_mut()[i * 30..(i + 1) * 30].fill(255);
        assert_eq!(symmetric_a8(&mask)[1], level);
    }
    for row in mask.data_mut().as_chunks_mut::<30>().0 {
        row[..15].fill(0);
    }
    assert_eq!(symmetric_a8(&mask)[1..4], [0, 128, 255]);
    for row in mask.data_mut().as_chunks_mut::<30>().0 {
        row.reverse();
    }
    assert_eq!(symmetric_a8(&mask)[1..4], [255, 128, 0]);
}
/// Signed distances are in physical pixels. Resolve the two sides of
/// a stroke independently, retaining fractional coverage until blending.
#[inline]
pub(super) fn edge(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

#[inline]
pub(super) fn clip_mask(value: f32) -> f32 {
    // Round normalized clip coverage to a half-precision mantissa before
    // multiplying by the source, including ties to even.
    if value < 1. / 16384. {
        // Binary16 subnormals have constant spacing of 2^-24.
        return (value * 16777216.).round_ties_even() / 16777216.;
    }
    let bits = value.to_bits();
    f32::from_bits((bits + 0xfff + ((bits >> 13) & 1)) & !0x1fff)
}

#[inline]
pub(super) fn band(outer: f32, inner: f32) -> f32 {
    (edge(outer) - edge(inner)).max(0.)
}

/// Evaluate a circular rounded-rectangle stroke on a 4x4 vertex grid.
/// The diagonal in each strip runs from its top-left to bottom-right.
/// Interpolating from the constant base of each triangle preserves the
/// last bit of the normalized distance at half-covered pixels.
pub(super) fn round_stroke([l, t, r, b]: [f32; 4], radius: f32, width: f32, x: f32, y: f32) -> f32 {
    let outer = radius + 0.5;
    let inv = outer.recip();
    let u = (l + radius - x).max(x - (r - radius));
    let v = (t + radius - y).max(y - (b - radius));
    let strip = |dist: f32, along: f32, span: f32| {
        let depth = outer - dist;
        if along * outer < depth * span {
            dist * inv
        } else {
            1. - depth / outer
        }
    };
    let d = if u > 0. && v > 0. {
        let dx = u * inv;
        let dy = v * inv;
        dx.mul_add(dx, dy * dy).sqrt()
    } else if v > 0. {
        let along = if y < t + radius {
            x - l - radius
        } else {
            r - radius - x
        };
        strip(v, along, r - l - 2. * radius)
    } else if u > 0. {
        let along = if x < l + radius {
            y - t - radius
        } else {
            b - radius - y
        };
        strip(u, along, b - t - 2. * radius)
    } else {
        0.
    };
    let inner = (radius - width - 0.5) / outer;
    ((1. - d) * outer).clamp(0., 1.) * ((d - inner) * outer).clamp(0., 1.)
}

/// Scale all corners together when adjacent radii overlap.
pub(super) fn normalize_corners([l, t, r, b]: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    let [tl, tr, br, bl] = c;
    let mut f = 1.0_f32;
    for (span, sum) in [
        (r - l, (tl + tr).max(bl + br)),
        (b - t, (tl + bl).max(tr + br)),
    ] {
        if sum > span && sum > 0. {
            f = f.min(span / sum);
        }
    }
    // A rounded product can exceed the available span by one ulp.
    // Keep valid sub-tangent radii on their original raster path.
    if c == [tl; 4] && f < 1. {
        let limit = (r - l).min(b - t).max(0.) * 0.5;
        return [(tl * f.max(0.)).min(limit); 4];
    }
    c.map(|v| v * f.max(0.))
}

pub(super) fn distance_edges(edges: [f32; 4], radii: [f32; 4], x: f32, y: f32) -> f32 {
    let [l, t, r, d] = edges;
    if radii != [radii[0]; 4] {
        // A corner can cross either midline. Test its own tangent square.
        let mut dist = (l - x).max(x - r).max(t - y).max(y - d);
        for (rad, (u, v)) in normalize_corners(edges, radii).into_iter().zip([
            (x - l, y - t),
            (r - x, y - t),
            (r - x, d - y),
            (x - l, d - y),
        ]) {
            if u < rad && v < rad {
                dist = dist.max(((rad - u).powi(2) + (rad - v).powi(2)).sqrt() - rad);
            }
        }
        return dist;
    }
    let (w, h) = ((r - l) * 0.5, (d - t) * 0.5);
    let radius = radii[0].min(w).min(h);
    let (x, y) = (x - l - w, y - t - h);
    let (a, b) = (x.abs() - w + radius, y.abs() - h + radius);
    a.max(b).min(0.) + (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() - radius
}

// Round the plane coefficients to shader precision, then round the
// dot product once. Two f32 products fit exactly in f64.
fn plane_weight(dx: f32, dy: f32, det: f32, [x, y]: Point) -> f32 {
    (f64::from(dx / det) * f64::from(x) + f64::from(dy / det) * f64::from(y)) as f32
}

// In normalized rectangle space the axis has length side/2. Project the
// half-pixel AA outset using its inverse squared length, then convert to
// circle space. Keeping these f32 stages separate preserves vertex rounding.
fn arc_inset(radius: f32, side: f32) -> f32 {
    let axis = side * 0.5;
    let normalized_radius = radius * axis.recip();
    (0.5 * axis) * (axis * axis).recip() * normalized_radius.recip()
}

fn follows_winding([a, b, c]: [usize; 3], order: [usize; 3]) -> bool {
    order == [a, b, c] || order == [b, c, a] || order == [c, a, b]
}

fn edge_equation(from: Point, to: Point, p: Point) -> f64 {
    let [x, y] = sub(to, from);
    let [dx, dy] = sub(p, from);
    f64::from(x) * f64::from(dy) - f64::from(y) * f64::from(dx)
}

pub(super) fn interpolation_determinant(ab: Point, ac: Point) -> (f32, bool) {
    let area = f64::from(ab[0]) * f64::from(ac[1]) - f64::from(ab[1]) * f64::from(ac[0]);
    let rounded = area.abs() as f32;
    let magnitude = if f64::from(rounded) > area.abs() {
        rounded.next_down()
    } else {
        rounded
    };
    (
        magnitude.copysign(area as f32),
        f64::from(magnitude) != area.abs(),
    )
}

// Adjacent tiles share two guard pixels. The first tile owns its
// leading pixel, so the next visible interval starts at stride + 1.
fn raster_tile_origin(position: f32, size: f32) -> f32 {
    let stride = size - 2.;
    ((position - 1.) / stride).floor().max(0.) * stride
}

// A rounded corner is rasterized as the band between the inner chord
// and the outer octagon. Interpolate the unsnapped arc coordinates on
// the snapped triangles, including the neighboring derivative lanes.
fn arc_coverage(
    radius: f32,
    size: Point,
    point: Point,
    step: Point,
    center: Point,
    extent: Point,
) -> Option<f32> {
    if radius <= 0.5 {
        return None;
    }
    // Build the AA mesh in normalized rectangle space. The vertex shader
    // projects onto each device axis before adding the translation.
    let octagon = 1. / (1. + std::f32::consts::FRAC_1_SQRT_2);
    let axis = |i: usize| {
        let half = size[i] * 0.5;
        let normalized = radius * half.recip();
        let outset = 0.5 / half;
        let viewport = extent[i].abs();
        let sign = extent[i].signum();
        let origin = raster_tile_origin((center[i] + point[i]) * sign, viewport);
        let base = center[i] * sign - origin;
        let translation = base + (radius - half) * sign;
        let project = |component: f32| {
            let device = (component * sign) * half + translation;
            let clip = device.mul_add(2. / viewport, -1.);
            let window = (f64::from(clip) + 1.) * f64::from(viewport) * 0.5;
            let mut pos = window as f32;
            if f64::from(pos) > window {
                pos = pos.next_down();
            }
            ((pos * 256.).round_ties_even() / 256. - base) * sign
        };
        [
            project(1. - normalized),
            project(1. - outset),
            project(1. + outset),
            project((-octagon).mul_add(normalized, 1.) + outset),
        ]
    };
    let [x0, xi, xo, xd] = axis(0);
    let [y0, yi, yo, yd] = axis(1);
    let grid = [[xo, y0], [xi, y0], [x0, yi], [x0, yo], [xd, yo], [xo, yd]];
    let diagonal = 1. - octagon;
    let [dx, dy] = size.map(|side| arc_inset(radius, side));
    let uv = [
        [1. + dx, 0.],
        [1. - dx, 0.],
        [0., 1. - dy],
        [0., 1. + dy],
        [diagonal + dx, 1. + dy],
        [1. + dx, diagonal + dy],
    ];
    let top = usize::from(extent[0] * extent[1] > 0.);
    let left = 1 - top;
    for ids in [[0, 1, 5], [1, 5, 2], [5, 2, 4], [2, 4, 3]] {
        // Use a consistent screen-space scan order regardless of corner rotation.
        let winding_order = ids;
        let mut ids = ids;
        ids.sort_unstable_by(|&j, &k| {
            (grid[j][top] * extent[top])
                .total_cmp(&(grid[k][top] * extent[top]))
                .then_with(|| {
                    (grid[j][left] * extent[left]).total_cmp(&(grid[k][left] * extent[left]))
                })
        });
        // Sorting picks the screen anchor but can reverse the other
        // vertices. Preserve the original cyclic order when accumulating UVs.
        let reversed = !follows_winding(winding_order, ids);
        let [a, b, c] = ids.map(|i| grid[i]);
        let ab = sub(b, a);
        let ac = sub(c, a);
        // Test each snapped edge independently, without first rounding
        // normalized weights or reconstructing the last one by subtraction.
        let winding = edge_equation(a, b, c);
        if winding == 0.
            || [(a, b), (b, c), (c, a)]
                .into_iter()
                .any(|(from, to)| edge_equation(from, to, point) * winding.signum() < 0.)
        {
            continue;
        }
        // Emit unit-circle coordinates at the vertices. The fragment
        // derivative must extrapolate the same plane for helper lanes,
        // even when their centers lie beyond the triangle boundary.
        let [a, b, c] = ids.map(|i| [1. + uv[i][left], uv[i][top]]);
        let db = sub(b, a);
        let dc = sub(c, a);
        let start = grid[ids[0]];
        let [x, y] = point;

        // Coarse derivatives use the screen top-left lane, even when
        // the local corner frame swaps or reverses the axes.
        let x0 = if step[0] * extent[0] < 0. {
            x + step[0]
        } else {
            x
        };
        let y0 = if step[1] * extent[1] < 0. {
            y + step[1]
        } else {
            y
        };
        // Keep the edge test above independent of reciprocal rounding.
        // Use one plane and accumulation order across all helper lanes.
        // The snapped edge vectors are binary fractions. Keep both
        // products wide until the determinant is formed, then truncate
        // its magnitude for interpolation only. Edge tests above retain
        // their own rounding and winding decisions.
        let (det, _) = interpolation_determinant(ab, ac);
        if det == 0. {
            continue;
        }
        let right = [x0 + extent[0].signum(), y0];
        let below = [x0, y0 + extent[1].signum()];
        // Evaluate the same two weight planes in every lane, even when
        // a derivative helper lies outside the triangle.
        let field = |p| {
            let offset = sub(p, start);
            let s = plane_weight(ac[1], -ac[0], det, offset);
            let t = plane_weight(-ab[1], ab[0], det, offset);
            let varying = |i: usize| {
                if reversed {
                    db[i].mul_add(s, dc[i].mul_add(t, a[i]))
                } else {
                    dc[i].mul_add(t, db[i].mul_add(s, a[i]))
                }
            };
            let u = varying(0);
            let v = varying(1);
            v.mul_add(v, u * (u - 2.))
        };
        let f = field(point);
        let origin = field([x0, y0]);
        let width = (field(right) - origin).abs() + (field(below) - origin).abs();
        // Fuse normalization and the half-pixel offset before saturation.
        return (width > 0.).then(|| (-f).mul_add(width.recip(), 0.5).clamp(0., 1.));
    }
    None
}

fn snap_vertex(p: Point) -> Point {
    p.map(|v| (v * 256.).round_ties_even() / 256.)
}

// Project a square pixel onto the normal of an asymmetric rounded path.
pub(super) fn path_cover(
    edges: [f32; 4],
    radii: [f32; 4],
    x: f32,
    y: f32,
    d: f32,
    tile: Point,
) -> f32 {
    // A forward difference also includes the quadratic term of the conic.
    // Its AA ramp can extend past the half-pixel diagonal.
    if d.abs() < 1. && radii != [radii[0]; 4] {
        let [l, t, r, b] = edges;
        let size = [r - l, b - t];
        // Estimate the screen derivative of the implicit conic over the
        // same 2x2 fragment quad for all four lanes.
        let step = |v: f32| if v.floor() as i32 & 1 == 0 { 1. } else { -1. };
        for (rad, (cx, cy, sx, sy)) in radii.into_iter().zip([
            (l, t, -1., -1.),
            (r, t, 1., -1.),
            (r, b, 1., 1.),
            (l, b, -1., 1.),
        ]) {
            let a = (x - cx) * sx + rad;
            let b = (y - cy) * sy + rad;
            if a > 0. && b > 0. {
                // Rotate the template with the corner, so the triangle
                // winding agrees at all four sides of the rectangle.
                let frame = |p, q| if sx == sy { [p, q] } else { [q, p] };
                if let Some(coverage) = arc_coverage(
                    rad,
                    frame(size[0], size[1]),
                    frame(a, b),
                    frame(sx * step(x), sy * step(y)),
                    frame(cx * sx - rad, cy * sy - rad),
                    frame(tile[0] * sx, tile[1] * sy),
                ) {
                    return coverage;
                }
                // Outside the outer chord there are no fragments, even
                // if the extrapolated conic derivative suggests coverage.
                if d >= 0.5 {
                    return 0.;
                }
                let width = (2. * a + sx * step(x)).abs() + (2. * b + sy * step(y)).abs();
                if width > 0. {
                    return edge((a * a + b * b - rad * rad) / width);
                }
            }
        }
    }
    edge(d)
}

// Device-space AA fringe of an affine rectangle. Raster hardware snaps
// triangle vertices to 8 subpixel bits before interpolating edge coverage.
pub(super) struct Quad {
    outer: [Point; 4],
    inner: [Point; 4],
}
impl Quad {
    /// A translated edge between device pixels also has a coverage fringe.
    pub(super) fn fractional_translation(m: sk::Transform) -> bool {
        m.is_translate() && (m.tx.fract() != 0. || m.ty.fract() != 0.)
    }

    #[cfg(any(feature = "gles", feature = "webgl2"))]
    pub(super) fn vertices(&self) -> [[f32; 4]; 4] {
        core::array::from_fn(|i| {
            [
                self.outer[i][0],
                self.outer[i][1],
                self.inner[i][0],
                self.inner[i][1],
            ]
        })
    }

    pub(super) fn new(world: sk::Transform, [l, t, r, b]: [f32; 4], scale: Point) -> Option<Self> {
        if r - l <= scale[0] || b - t <= scale[1] {
            return None;
        }
        let ring = |sign: f32| {
            let dx = sign * scale[0] * 0.5;
            let dy = sign * scale[1] * 0.5;
            [
                [l - dx, t - dy],
                [r + dx, t - dy],
                [r + dx, b + dy],
                [l - dx, b + dy],
            ]
            .map(|[x, y]| {
                let mut p = sk::Point::from_xy(x, y);
                world.map_point(&mut p);
                snap_vertex([p.x, p.y])
            })
        };
        Some(Self {
            outer: ring(1.),
            inner: ring(-1.),
        })
    }
    pub(super) fn coverage(&self, p: Point) -> f32 {
        let mut value = 1f32;
        // Indexed AA strip in clockwise corner numbering. The endpoints
        // determine the diagonal on each side after subpixel snapping.
        for (i, j) in [(0, 1), (2, 1), (2, 3), (3, 0)] {
            let (a, b, c, d) = (self.outer[i], self.outer[j], self.inner[i], self.inner[j]);
            let side = |u, v, w| cross(sub(v, u), sub(w, u));
            let w = side(a, b, c);
            let h = side(c, d, b);
            if w == 0. || h == 0. {
                continue;
            }
            // The diagonal from the inner start to the outer end splits
            // the edge into two triangles with opposite constant bases.
            let v = if side(c, b, p) * w < 0. {
                side(a, b, p) / w
            } else {
                1. - side(c, d, p) / h
            };
            value = value.min(v);
        }
        value.max(0.)
    }
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn offset(a: Point, b: Point, t: f32) -> Point {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}
fn cross(a: Point, b: Point) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn normal(a: Point, b: Point) -> Option<Point> {
    let [x, y] = sub(b, a);
    let len = x.hypot(y);
    if len > 0. {
        Some([-y / len, x / len])
    } else {
        None
    }
}
/// Source-over for neutral layers. Store the premultiplied complement
/// (alpha - gray), so independent rounding of coverage and opacity
/// preserves the contribution of light colors over transparent pixels.
pub(super) fn gray_layers(layers: &[(u8, u8, f32)]) -> sk::PremultipliedColorU8 {
    let (mut alpha, mut dark) = (0u32, 0u32);
    for &(gray, opacity, coverage) in layers {
        let color = (u32::from(gray) * u32::from(opacity) + 127) / 255;
        let quantize = |v: u32| (v as f32 * coverage).round_ties_even() as u32;
        let a = quantize(opacity.into());
        let over = |v: u32| (v * (255 - a) + 127) / 255;
        dark = a - quantize(color) + over(dark);
        alpha = a + over(alpha);
    }
    let gray = (alpha - dark) as u8;
    sk::PremultipliedColorU8::from_rgba(gray, gray, gray, alpha as u8).unwrap()
}

// Scan a non-zero winding polygon as horizontal trapezoids. Use the
// subpixel conventions of Skia's CPU analytic rasterizer (SkAnalyticEdge
// and SkScan_AAAPath). Coordinates below are physical pixels.
#[derive(Clone, Copy)]
struct Line {
    start: Point,
    end_y: f32,
    slope: f32,
    inverse: f32,
    winding: i32,
}

fn ratio(a: i64, b: i64) -> f32 {
    // 26.6 deltas, 16.16 result. Short edges use a fixed-point reciprocal.
    // Integer slopes are exactly representable. Preserve aligned
    // endpoints instead of losing a bit to the reciprocal approximation.
    let fixed = if a % b == 0 {
        (a / b) << 16
    } else if (8..1024).contains(&b.abs()) && a.abs() < 4096 {
        (a * ((1 << 22) / b)) >> 6
    } else {
        (a << 16) / b
    };
    fixed as f32 / 65536.
}
impl Line {
    fn new(mut a: Point, mut b: Point) -> Option<Self> {
        let winding = if a[1] > b[1] {
            std::mem::swap(&mut a, &mut b);
            -1
        } else {
            1
        };
        let dy = ((b[1] - a[1]) * 64.) as i64;
        if dy == 0 {
            return None;
        }
        let dx = ((b[0] - a[0]) * 64.).floor() as i64;
        Some(Self {
            start: a,
            end_y: b[1],
            slope: ratio(dx, dy),
            inverse: if dx == 0 { 0. } else { ratio(dy, dx).abs() },
            winding,
        })
    }
    fn x(&self, y: f32) -> f32 {
        self.start[0] + (y - self.start[1]) * self.slope
    }
}

// Coverage to the right of a left edge, or left of a right edge.
// A boundary crossing two columns produces complementary triangles.
// Quantize the triangle legs before multiplying, not just the final area.
fn wedge([l, r]: Point, inv: f32, x: f32, full: i32, right: bool, overlap: bool) -> i32 {
    let v = if x >= r {
        full
    } else if x + 1. <= l {
        0
    } else {
        let first = x + 1. - l;
        let last = r - x;
        let triangle = |base: f32| {
            let q = (base * 32.) as i64;
            ((q * q * (inv * 32.) as i64) >> 8) as i32
        };
        match (r.ceil() - l.floor()) as i32 {
            1 => {
                let dx = (l - x + r - x) * 0.5;
                let extent = if right { dx } else { 1. - dx };
                // When both boundary wedges touch the same column, remove
                // each excluded area from the full mask before accumulation.
                if overlap {
                    return full - ((((1. - extent) * 256.) as i32 * full) >> 8);
                }
                return ((extent * 256.) as i32 * if full == 255 { 256 } else { full }) >> 8;
            }
            2 => {
                if first <= 1. {
                    triangle(first)
                } else {
                    full - triangle(last)
                }
            }
            _ if first <= 1. => (128. * first * first * inv) as i32,
            _ if last <= 1. => full - (128. * last * last * inv) as i32,
            _ => ((first - 0.5) * inv * 256.) as i32,
        }
    }
    .clamp(0, full);
    if right { full - v } else { v }
}

fn span(row: &mut [u8], left: Line, right: Line, y: f32, h: f32) {
    let (a, c) = (left.x(y), right.x(y));
    let (mut b, mut d) = (left.x(y + h), right.x(y + h));
    if b > d {
        // Collapse a crossing inside the last subrow to a shared endpoint.
        b = (a.min(b).max(c.min(d)) + a.max(b).min(c.max(d))) * 0.5;
        d = b;
    }
    let lo = a.min(b).floor();
    let hi = c.max(d).ceil();
    // Preserve the full 8.8 height through area multiplication. Only
    // the stored A8 coverage saturates at 255 (a half pixel is 128).
    let height = (h * 256.) as i32;
    let full = height.min(255);
    let overlap = a.max(b).ceil() > c.min(d).floor();
    let end = (hi as usize).min(row.len());
    for (i, pixel) in row[..end].iter_mut().enumerate().skip(lo as usize) {
        let x = i as f32;
        let alpha = if hi - lo == 1. {
            (((c - a + d - b) * 128.) as i32 * height) >> 8
        } else {
            wedge([a.min(b), a.max(b)], left.inverse, x, full, false, overlap)
                + wedge([c.min(d), c.max(d)], right.inverse, x, full, true, overlap)
                - full
        };
        *pixel = pixel.saturating_add(alpha.clamp(0, full) as u8);
    }
}

/// Emit A8 rows for implicitly closed, straight-edged device-space contours.
/// The caller clears the destination first. Rows outside the vertical bounds
/// are omitted. None means unsupported coordinates, before any callback.
/// Curves must be flattened by the caller using its device-space tolerance.
pub(super) fn polygon_rows(
    [stride, height]: [usize; 2],
    contours: &[&[Point]],
    rule: sk::FillRule,
    mut emit: impl FnMut(usize, &[u8]),
) -> Option<()> {
    let snap = |[x, y]: Point| [(x * 256.).floor() / 256., (y * 4. + 0.5).floor() / 4.];
    let mut lines = Vec::new();
    for &path in contours {
        if !path
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() < 32768.)
        {
            return None;
        }
        if path.len() >= 3 {
            lines.extend(
                path.iter()
                    .zip(path.iter().cycle().skip(1))
                    .filter_map(|(&a, &b)| Line::new(snap(a), snap(b))),
            );
        }
    }
    let mut active = Vec::with_capacity(lines.len());

    let mut row = vec![0u8; stride];
    let top = lines.iter().map(|l| l.start[1] as usize).min().unwrap_or(0);
    let bottom = lines
        .iter()
        .map(|l| l.end_y.ceil() as usize)
        .max()
        .unwrap_or(0)
        .min(height);
    for j in top..bottom {
        row.fill(0);
        let mut y = j as f32;
        while y < (j + 1) as f32 {
            active.clear();
            let mut h = (j + 1) as f32 - y;
            for &line in &lines {
                if line.start[1] > y {
                    h = h.min(line.start[1] - y);
                } else if line.end_y > y {
                    active.push(line);
                    h = h.min(line.end_y - y);
                }
            }
            active.sort_unstable_by(|a, b| {
                a.x(y).total_cmp(&b.x(y)).then(a.slope.total_cmp(&b.slope))
            });
            if h == 0.75 || active.windows(2).any(|p| p[0].x(y + 1.) > p[1].x(y + 1.)) {
                h = 0.25;
            }
            let mut winding = 0;
            let mut start = None;
            for &line in &active {
                if winding == 0 {
                    start = Some(line);
                }
                winding = match rule {
                    sk::FillRule::Winding => winding + line.winding,
                    sk::FillRule::EvenOdd => winding ^ 1,
                };
                if winding == 0
                    && let Some(left) = start.take()
                {
                    span(&mut row, left, line, y, h);
                }
            }
            y += h;
        }
        emit(j, &row);
    }
    Some(())
}

fn fill_polygon(map: &mut sk::Pixmap, path: &[Point], ink: u32) -> Option<()> {
    let stride = map.width() as usize;
    let [_, r, g, b] = ink.to_be_bytes();
    let src = sk::ColorU8::from_rgba(r, g, b, 255).premultiply();
    polygon_rows(
        [stride, map.height() as usize],
        &[path],
        sk::FillRule::Winding,
        |j, row| {
            let pixels = &mut map.pixels_mut()[j * stride..(j + 1) * stride];
            for (dst, &alpha) in pixels.iter_mut().zip(row) {
                if alpha != 0 {
                    *dst = super::paint::source_over_a8(*dst, src, alpha);
                }
            }
        },
    )
}

pub(super) fn stroke_join(
    map: &mut sk::Pixmap,
    origin: Point,
    p: [Point; 3],
    width: f32,
    ink: u32,
) -> Option<()> {
    if !width.is_finite() || width <= 0. || !p.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let [a, b, c] = p;
    let (u, v) = (normal(a, b)?, normal(b, c)?);
    let k = 1. + u[0] * v[0] + u[1] * v[1];
    if k < 0.125 {
        return None;
    } // miter limit of four
    let r = if cross(u, v) > 0. {
        -width * 0.5
    } else {
        width * 0.5
    };
    // The two inside edges overlap. Let winding resolve their intersection
    // after quantization instead of rounding an extra join vertex.
    let path = [
        offset(a, u, r),
        offset(b, [u[0] + v[0], u[1] + v[1]], r / k),
        offset(c, v, r),
        offset(c, v, -r),
        offset(b, v, -r),
        b,
        offset(b, u, -r),
        offset(a, u, -r),
    ];
    // Stroke in device coordinates. Translate only after offsetting:
    // the rounding of a miter depends on the precision of the device point.
    let path = path.map(|p| sub(p, origin));
    fill_polygon(map, &path, ink)
}
#[cfg(test)]
mod tests {
    #[test]
    fn diagonal_matches_canvas_readback() {
        // Chrome 159.0.8154.59, 3x3 Canvas2D, willReadFrequently, black fill.
        let triangle = [[0., 0.], [3., 0.], [0., 3.]];
        let mut alpha = [[0; 3]; 3];
        super::polygon_rows(
            [3, 3],
            &[&triangle],
            super::sk::FillRule::Winding,
            |y, row| {
                alpha[y].copy_from_slice(row);
            },
        )
        .unwrap();
        assert_eq!(alpha, [[255, 255, 128], [255, 128, 0], [128, 0, 0]]);
    }

    #[test]
    fn polygon_contours_respect_fill_rule_and_clipping() {
        use super::sk::FillRule::{EvenOdd, Winding};
        let outer = [[-1., -1.], [4., -1.], [4., 4.], [-1., 4.]];
        let mut inner = [[1., 1.], [2., 1.], [2., 2.], [1., 2.]];
        let render = |rule, hole: &[[f32; 2]]| {
            let mut pixels = [[0; 3]; 3];
            super::polygon_rows([3, 3], &[&outer, hole], rule, |y, row| {
                pixels[y].copy_from_slice(row);
            })
            .unwrap();
            pixels
        };
        let mut ring = [[255; 3]; 3];
        ring[1][1] = 0;
        assert_eq!(render(Winding, &inner), [[255; 3]; 3]);
        assert_eq!(render(EvenOdd, &inner), ring);
        inner.reverse();
        assert_eq!(render(Winding, &inner), ring);
        assert_eq!(render(EvenOdd, &inner), ring);
        inner[0][0] = f32::NAN;
        assert_eq!(
            super::polygon_rows([3, 3], &[&outer, &inner], Winding, |_, _| panic!()),
            None
        );
    }

    #[test]
    fn unit_square_has_full_coverage() {
        let mut image = super::sk::Pixmap::new(1, 1).unwrap();
        super::fill_polygon(
            &mut image,
            &[[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            0xffffff,
        )
        .unwrap();
        assert_eq!(image.data(), &[255; 4]);
    }

    #[test]
    fn stroke_grid_respects_translation_and_thickness() {
        for radius in [3., 4.5, 6., 9.] {
            let sample = |x, y| super::round_stroke([0., 0., 48., 36.], radius, 2., x, y);
            for x in [10., 15., 25., 37.] {
                for (y, expected) in [(-1., 0.), (0., 0.5), (1., 1.), (2., 0.5), (3., 0.)] {
                    assert!((sample(x, y) - expected).abs() < 1e-5);
                    assert_eq!(sample(x, y), sample(48. - x, 36. - y));
                    assert_eq!(
                        sample(x, y),
                        super::round_stroke([16., 8., 64., 44.], radius, 2., x + 16., y + 8.)
                    );
                }
            }
        }
    }

    #[test]
    fn half_and_vertex_rounding_use_even_ties() {
        let step = 1. / 16777216.;
        assert_eq!(super::clip_mask(step * 0.5), 0.);
        assert_eq!(super::clip_mask(step * 1.5), step * 2.);
        assert_eq!(super::clip_mask(0.5 + 1. / 4096.), 0.5);
        assert_eq!(
            super::snap_vertex([0.5 / 256., -1.5 / 256.]),
            [0., -2. / 256.]
        );
    }

    #[test]
    fn arc_ramp_stays_within_the_mesh() {
        let edges = [0., 0., 100., 100.];
        let cover = |r, x, y| {
            let radii = [r, 4., 6., 8.];
            let d = super::distance_edges(edges, radii, x, y);
            super::path_cover(edges, radii, x, y, d, [128., 128.])
        };
        assert_eq!(cover(7., 1.5, 1.5), 0.);
        assert!(cover(16., -0.5, 15.5) > 0.);
        assert_eq!(cover(16., -1.5, 15.5), 0.);
    }

    #[test]
    fn derivative_helpers_preserve_weights_outside_all_three_edges() {
        for [s, t] in [
            [0.75, 0.5],
            [-0.125, 0.5],
            [0.5, -0.125],
            [0., 1.],
            [1., 0.],
        ] {
            let p = [s * 4., t * 2.];
            assert_eq!(super::plane_weight(2., 0., 8., p), s);
            assert_eq!(super::plane_weight(0., 4., 8., p), t);
        }
    }

    #[test]
    fn rotating_the_anchor_preserves_winding_but_swapping_edges_reverses_it() {
        let original = [4, 2, 7];
        let mut order = original;
        for _ in 0..3 {
            assert!(super::follows_winding(original, order));
            let [a, b, c] = order;
            assert!(!super::follows_winding(original, [a, c, b]));
            order.rotate_left(1);
        }
    }

    #[test]
    fn plane_weight_preserves_cancellation_and_winding() {
        // 4097^2 - 4096 * 4098 = 1. Rounding each product to f32
        // separately would discard the residual.
        let p = [4097., 4098.];
        assert_eq!(super::plane_weight(4097., -4096., 1., p), 1.);
        assert_eq!(super::plane_weight(-4097., 4096., -1., p), 1.);
    }

    #[test]
    fn edge_equation_keeps_the_last_subpixel_of_a_thin_triangle() {
        // Adjacent lattice vectors with a one-unit determinant in 24.8.
        let unit = 1. / 256.;
        let a = [0., 0.];
        let b = [128., 128. - unit];
        let c = [128. + unit, 128.];
        let area = f64::from(unit).powi(2);
        assert_eq!(super::edge_equation(a, b, c), area);
        assert_eq!(super::edge_equation(b, a, c), -area);
        assert_eq!(super::edge_equation(a, b, b), 0.);
    }

    #[test]
    fn interpolation_area_truncates_magnitude_for_both_windings() {
        for n in [1., 2., 3., 4., 5., 6., 7., 8.] {
            let ab = [32., 1. / 256.];
            let ac = [n / 256., 32.];
            let exact = 1024. - f64::from(n) / 65536.;
            let (area, lost) = super::interpolation_determinant(ab, ac);
            assert!(f64::from(area) <= exact && f64::from(area.next_up()) > exact);
            assert_eq!(lost, f64::from(area) != exact);
            assert_eq!(super::interpolation_determinant(ac, ab), (-area, lost));
        }
    }

    #[test]
    fn arc_coverage_falls_across_the_edge_in_each_orientation() {
        for sx in [-1., 1.] {
            for sy in [-1., 1.] {
                for r in [4., 9.5, 17., 32., 51.25] {
                    let sample = |offset: f32| {
                        let distance = r + offset;
                        super::arc_coverage(
                            r,
                            [128., 160.],
                            [0.6 * distance, 0.8 * distance],
                            [sx, -sy],
                            [0.; 2],
                            [sx * 512., sy * 256.],
                        )
                        .unwrap()
                    };
                    let (inner, center, outer) = (sample(-0.25), sample(0.), sample(0.25));
                    assert!(inner <= 1. && inner > center && center > outer && outer >= 0.);
                }
            }
        }
    }

    #[test]
    fn non_square_corner_matches_normalized_vertex_projection() {
        // Independent Chrome 159 RGB readback, 104 x 72 device rectangle.
        let coverage = super::arc_coverage(
            13.,
            [104., 72.],
            [3.5, 12.5],
            [1., -1.],
            [-125., -597.],
            [-1088., -256.],
        )
        .unwrap();
        let [r, g, b, a] = super::super::paint::mesh_source([114, 120, 137, 255], coverage);
        assert_eq!([r, g, b].map(|v| v + (255 - a)), [182, 185, 194]);
    }

    #[test]
    fn tile_overlap_keeps_the_last_visible_pixel() {
        for size in [128., 256., 384.] {
            let stride = size - 2.;
            assert_eq!(super::raster_tile_origin(0.5, size), 0.);
            for tile in 1..=4 {
                let offset = tile as f32 * stride;
                assert_eq!(
                    super::raster_tile_origin(offset + 0.5, size),
                    offset - stride
                );
                assert_eq!(super::raster_tile_origin(offset + 1.5, size), offset);
            }
        }
    }

    #[test]
    fn arc_interpolation_repeats_across_tiles() {
        for r in [3., 7.25, 13., 18., 30.] {
            let point = [r * 0.6, r * 0.8];
            let a = super::arc_coverage(r, [64., 80.], point, [1., -1.], [0.; 2], [512., 256.])
                .unwrap();
            let b = super::arc_coverage(
                r,
                [64., 80.],
                point,
                [1., -1.],
                [510. * 8., 254. * 32.],
                [512., 256.],
            )
            .unwrap();
            assert!((a - 0.5).abs() < 0.01 && (a - b).abs() < 0.001);
        }
    }

    use super::*;
    #[test]
    fn device_fringe_is_orientation_independent() {
        for scale in [1., -1.] {
            let transform = sk::Transform::from_row(scale, 0., 0., 1., 32., 12.);
            let q = Quad::new(transform, [-10., -5., 10., 5.], [1., 1.]).unwrap();
            assert_eq!(q.coverage([32., 12.]), 1.);
            assert_eq!(q.coverage([32., 7.]), 0.5);
            assert_eq!(q.coverage([42., 12.]), 0.5);
            assert_eq!(q.coverage([43., 12.]), 0.);
        }
        assert!(Quad::new(sk::Transform::identity(), [0., 0., 0.5, 3.], [1., 1.]).is_none());
    }

    #[test]
    fn fractional_ring_matches_parallel_curve() {
        for scale in [0.75, 1.25, 1.5, 1.75, 2.25] {
            let w = 1.25 * scale;
            let r = 4. * scale;
            for i in 0..30 {
                let x = i as f32 * 0.25;
                let outer = distance_edges([0., 0., 24., 24.], [r; 4], x, x);
                let inner = distance_edges([w, w, 24. - w, 24. - w], [r - w; 4], x, x);
                assert!((band(outer, inner) - band(outer, outer + w)).abs() < 1e-5);
                assert_eq!(band(inner, outer), 0.);
            }
        }
        assert_eq!(band(-0.125, 0.125), 0.25);
    }
    #[test]
    fn scan_clips_and_reverses() {
        let mut a = sk::Pixmap::new(11, 9).unwrap();
        let mut b = a.clone();
        let mut path = [[-1., -1.], [12., -1.], [-1., 12.]];
        fill_polygon(&mut a, &path, 0xffffff).unwrap();
        path.reverse();
        fill_polygon(&mut b, &path, 0xffffff).unwrap();
        assert_eq!(a.data(), b.data());
        assert_eq!(a.pixels()[0].alpha(), 255);
        assert_eq!(a.pixels()[98].alpha(), 0);
        assert!((126..=129).contains(&a.pixels()[10].alpha()));
    }
    #[test]
    fn neutral_compositing_preserves_transparency_and_premultiplication() {
        assert_eq!(gray_layers(&[(255, 255, 0.)]).alpha(), 0);
        let white = gray_layers(&[(255, 128, 0.5)]);
        assert_eq!((white.red(), white.alpha()), (64, 64));
        for step in 0..=256 {
            let t = step as f32 / 256.;
            let pixel = gray_layers(&[(40, 127, t), (200, 85, 1. - t)]);
            assert!(pixel.red() <= pixel.alpha());
            assert_eq!(pixel.red(), pixel.green());
        }
    }

    #[test]
    fn translated_joins_are_independent_of_path_direction() {
        for size in [11., 17., 23., 37., 53.] {
            let origin = [107.25, 83.75];
            let mut points =
                [[0.1, 0.4], [0.6, 0.8], [0.88, 0.18]].map(|v| offset(origin, v, size));
            let mut a = sk::Pixmap::new(64, 64).unwrap();
            let mut b = a.clone();
            stroke_join(&mut a, origin, points, 0.12 * size, 0xadbcef).unwrap();
            points.reverse();
            stroke_join(&mut b, origin, points, 0.12 * size, 0xadbcef).unwrap();
            assert_eq!(a.data(), b.data());
            assert!(a.pixels().iter().any(|p| p.alpha() > 0));
        }
    }

    #[test]
    fn joined_stroke_preserves_area_and_winding() {
        let mut a = sk::Pixmap::new(23, 19).unwrap();
        let mut b = a.clone();
        let mut points = [[2.25, 3.5], [14.25, 3.5], [14.25, 12.5]];
        stroke_join(&mut a, [0.; 2], points, 2.5, 0x80ff20).unwrap();
        points.reverse();
        stroke_join(&mut b, [0.; 2], points, 2.5, 0x80ff20).unwrap();
        assert_eq!(a.data(), b.data());
        let sum = a
            .pixels()
            .iter()
            .map(|p| p.alpha() as f32 / 255.)
            .sum::<f32>();
        assert!((sum - 21. * 2.5).abs() < 0.1);
        assert!(stroke_join(&mut b, [0.; 2], [[0.; 2]; 3], 1., 0).is_none());
        assert_eq!(a.data(), b.data());
    }
}

#[test]
fn stroke_edges_cancel_inside_holes_and_preserve_symmetry() {
    let mut b = sk::PathBuilder::new();
    b.push_rect(sk::Rect::from_xywh(2., 2., 12., 10.).unwrap());
    b.move_to(5., 5.);
    b.line_to(5., 9.);
    b.line_to(11., 9.);
    b.line_to(11., 5.);
    b.close();
    let path = b.finish().unwrap();
    let strike = Strike::new(&path, [33, 72, 189, 255], true).unwrap();
    let mut dst = sk::Pixmap::new(16, 14).unwrap();
    strike.paint(&mut dst);
    let row = &dst.pixels()[6 * 16..7 * 16];
    assert_eq!(row[7].alpha(), 0);
    assert_eq!(row[3], strike.color);
    assert!(row[1].alpha() > 0 && row[1].alpha() < row[2].alpha());
    assert!(row.iter().eq(row.iter().rev()));
}

#[test]
fn vector_strike_integrates_clipped_quadratic_spans() {
    let mut builder = sk::PathBuilder::new();
    builder.move_to(-1., -1.);
    builder.quad_to(8., 2., 2., 7.);
    builder.line_to(0., 5.);
    builder.close();
    let path = builder.finish().unwrap();
    let strike = Strike::new(&path, [0, 0, 0, 255], false).unwrap();
    let mut dst = sk::Pixmap::new(6, 6).unwrap();
    strike.paint(&mut dst);
    let [left, top] = strike.origin;
    let mut samples = sk::Mask::new(strike.width as u32 * 6, strike.rows.len() as u32 * 5).unwrap();
    scan_strike(
        &path,
        &mut samples,
        sk::Transform::from_row(6., 0., 0., 5., -6. * left as f32, -5. * top as f32),
    )
    .unwrap();
    let raw = symmetric_a8(&samples);
    for (i, p) in dst.pixels().iter().enumerate() {
        let j = (i as i32 / 6 - top) * strike.width + i as i32 % 6 - left;
        assert_eq!(p.alpha(), strike.transfer[raw[j as usize] as usize]);
    }
}

#[test]
fn normalized_uniform_corners_only_clamp_overshoot() {
    for size in [24_f32, 48., 96.] {
        let result = normalize_corners([0., 0., size, size], [10000.; 4]);
        assert_eq!(result, [size * 0.5; 4]);
    }
    for size in [28_f32, 56., 112.] {
        let below = 10000. * (size / 20000.);
        assert!(below < size * 0.5);
        assert_eq!(
            normalize_corners([0., 0., size, size], [10000.; 4]),
            [below; 4]
        );
    }
    for (width, height) in [(24_f32, 80.), (65., 24.)] {
        let edges = [0., 0., width, height];
        assert_eq!(normalize_corners(edges, [10000.; 4]), [12.; 4]);
        assert_eq!(normalize_corners(edges, [4.; 4]), [4.; 4]);
    }
}
