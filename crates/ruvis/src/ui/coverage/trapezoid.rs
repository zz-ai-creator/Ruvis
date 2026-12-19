//! Fixed point scan conversion for stroke outlines. Arithmetic follows
//! SkAnalyticEdge and SkScan_AAAPath (see LICENSE-Skia).
use std::{vec, vec::Vec};
const ONE: i64 = 1 << 16;
fn div(a: i64, b: i64) -> i64 {
    if (8..1024).contains(&b.abs()) && a.abs() < 4096 {
        (a * ((1 << 22) / b)) >> 6
    } else {
        (a << 16) / b
    }
}
#[derive(Clone, Copy)]
struct Edge {
    top: i32,
    bottom: i32,
    x: i64,
    dx: i64,
    dy: i64,
    w: i32,
}
impl Edge {
    fn at(self, y: i32) -> i64 {
        self.x + ((self.dx * i64::from(y - self.top)) >> 2)
    }
}
// Quantize the legs before multiplying, as in partial_triangle_to_alpha.
fn triangle(a: i64, b: i64) -> i64 {
    (((a >> 11).pow(2) * (b >> 11)) >> 8) & 255
}
fn ceil(x: i64) -> i64 {
    (x + ONE - 1) >> 16
}
// Excluded area at the left edge. Reflect the right edge before calling.
fn excluded(x: i64, l: i64, r: i64, dy: i64, full: i64, split: bool, factor: i64) -> i64 {
    let first = l >> 16;
    let end = ceil(r);
    if x < first {
        return full;
    }
    if x >= end {
        return 0;
    }
    let a = (first + 1) * ONE - l;
    let b = r - (end - 1) * ONE;
    match end - first {
        1 if split => full - ((((ONE + a - b) >> 9) * factor) >> 8),
        1 => (((ONE - a + b) >> 9) * full) >> 8,
        2 if x == first => full - triangle(a, dy),
        2 => triangle(b, dy),
        _ if x == first => full - triangle(a, dy),
        _ if x == end - 1 => (b * ((b * dy) >> 16)) >> 25,
        _ => (((b * dy) >> 16) + (dy >> 1) + (end - 2 - x) * dy) >> 8,
    }
}
fn trapezoid(
    row: &mut Vec<[i32; 3]>,
    left: Edge,
    right: Edge,
    y: i32,
    next: i32,
    direct: bool,
    budget: &mut usize,
) -> Option<()> {
    let (a, b) = (left.at(y), right.at(y));
    let (mut c, mut d) = (left.at(next), right.at(next));
    if c > d {
        c = (c + d) / 2;
        d = c;
    }
    let (l, r) = (a.min(c), a.max(c));
    let (u, v) = (b.min(d), b.max(d));
    let start = l >> 16;
    let end = ceil(v);
    let full = if next - y == 4 {
        255
    } else {
        i64::from(next - y) * 64
    };
    let split = ceil(r) <= u >> 16;
    *budget = budget.checked_sub(usize::try_from(end - start).ok()?)?;
    let mut prev = 0;
    let factor = if direct && full == 255 { 256 } else { full };
    for x in start..end {
        let alpha = if end == start + 1 {
            (((b - a + d - c) >> 9) * factor) >> 8
        } else {
            full - excluded(x, l, r, left.dy, full, split, factor)
                - excluded(-1 - x, -v, -u, right.dy, full, split, factor)
        }
        .clamp(0, 255) as i32;
        if alpha != 0 {
            if alpha == prev {
                row.last_mut()?[1] += 1;
            } else {
                row.push([x as i32, x as i32 + 1, alpha]);
            }
        }
        prev = alpha;
    }
    Some(())
}
#[derive(Clone, Copy)]
pub(super) enum Segment {
    Line,
    QuadStart,
    QuadNext,
}

// RunBasedAdditiveBlitter::flush snaps the accumulated run, never
// individual wedges, direct full-row writes or small mask storage.
fn flush(partial: &[[i32; 3]], events: &mut Vec<(i32, i32)>, row: &mut Vec<[i32; 3]>) {
    events.clear();
    for &[l, r, a] in partial {
        events.push((l, a));
        events.push((r, -a));
    }
    events.sort_unstable();
    let (mut x, mut sum) = (0, 0);
    for &(end, delta) in events.iter() {
        if end > x && sum >= 8 {
            row.push([x, end, if sum > 247 { 255 } else { sum }]);
        }
        sum += delta;
        x = end;
    }
}

pub(super) fn scan(
    edges: &[([f32; 4], Segment)],
    runs: bool,
    rows: &mut [Vec<[i32; 3]>],
) -> Option<()> {
    let mut bands = vec![Vec::new(); rows.len()];
    // SkAnalyticEdge::goY shifts the slope separately for each
    // quarter-, half- or full-row advance. Retain the same breakpoints
    // across active edges and carry X across successive curve segments.
    let mut cuts = vec![false; rows.len() * 4 + 1];
    for &([_, a, _, b], _) in edges {
        for v in [a, b] {
            *cuts.get_mut((v * 4.).round() as usize)? = true;
        }
    }
    let mut last_x = 0;
    let mut budget = 262144usize;
    for &([mut x, mut y, mut u, mut v], kind) in edges {
        let w = if y > v {
            core::mem::swap(&mut x, &mut u);
            core::mem::swap(&mut y, &mut v);
            -1
        } else {
            1
        };
        let top_y = (y * 4.).round() as i32;
        let bottom = (v * 4.).round() as i32;
        if top_y == bottom {
            continue;
        }
        let origin = if matches!(kind, Segment::QuadNext) {
            last_x
        } else {
            (x * 65536.) as i64
        };
        let dx = ((u * 65536.) as i64 - origin) >> 10;
        let dy = i64::from(bottom - top_y) * 16;
        let slope = div(dx, dy);
        let inv = if !matches!(kind, Segment::Line) {
            (slope >> 10).abs()
        } else {
            slope.abs()
        };
        let mut edge = Edge {
            top: top_y,
            bottom,
            x: origin,
            dx: slope,
            dy: if dx == 0 || inv == 0 {
                i32::MAX as i64
            } else if inv < 1024 {
                (1 << 22) / inv
            } else {
                div(dy, dx).abs()
            },
            w,
        };
        for i in top_y.div_euclid(4)..(bottom + 3).div_euclid(4) {
            budget = budget.checked_sub(1)?;
            bands.get_mut(i as usize)?.push(edge);
            let limit = bottom.min((i + 1) * 4);
            while edge.top < limit {
                let end = (edge.top + 1..limit)
                    .find(|&j| cuts[j as usize])
                    .unwrap_or(limit);
                let shift = match end - edge.top {
                    4 => 0,
                    2 => 1,
                    _ => 2,
                };
                edge.x += edge.dx >> shift;
                edge.top += 4 >> shift;
            }
        }
        last_x = edge.x;
    }
    let mut active = Vec::new();
    let mut partial = Vec::new();
    let mut events = Vec::new();
    for (i, band) in bands.iter().enumerate() {
        if band.is_empty() {
            continue;
        }
        let mut y = i as i32 * 4;
        partial.clear();
        let end = y + 4;
        while y < end {
            let mut next = end;
            active.clear();
            for &e in band {
                if e.top > y {
                    next = next.min(e.top)
                } else if e.bottom > y {
                    active.push(e);
                    next = next.min(e.bottom)
                }
            }
            active.sort_unstable_by_key(|e| (e.at(y), e.dx));
            if next - y == 3 || active.windows(2).any(|p| p[0].at(next) > p[1].at(next)) {
                next = y + 1
            }
            let mut winding = 0;
            let mut start = None;
            let mut previous = i64::MIN;
            for (index, &edge) in active.iter().enumerate() {
                if winding == 0 {
                    start = Some(edge);
                }
                winding += edge.w;
                if winding == 0 {
                    let left = start.take()?;
                    // SkScan_AAAPath uses a direct full-row write only when
                    // adjacent wedges cannot touch the same destination cell.
                    let direct = previous <= (left.at(y).min(left.at(next)) >> 16)
                        && active
                            .get(index + 1)
                            .is_none_or(|e| edge.at(next) + ONE < e.at(y) - e.dx.abs());
                    previous = ceil(edge.at(y).max(edge.at(next)));
                    trapezoid(
                        if runs && (!direct || next - y != 4) {
                            &mut partial
                        } else {
                            &mut rows[i]
                        },
                        left,
                        edge,
                        y,
                        next,
                        direct,
                        &mut budget,
                    )?;
                }
            }
            if winding != 0 {
                return None;
            }
            y = next;
        }
        if !partial.is_empty() {
            flush(&partial, &mut events, &mut rows[i]);
        }
    }
    Some(())
}

#[test]
fn winding_preserves_partial_coverage_of_overlapping_contours() {
    let mut rows = vec![Vec::new()];
    let edges = [
        ([0.25, 0., 0.25, 1.], Segment::Line),
        ([2.75, 1., 2.75, 0.], Segment::Line),
    ];
    scan(&edges, false, &mut rows).unwrap();
    assert_eq!(rows[0], [[0, 1, 192], [1, 2, 255], [2, 3, 192]]);
    let mut twice = vec![Vec::new()];
    scan(&edges.repeat(2), false, &mut twice).unwrap();
    assert_eq!(rows, twice);
    let mut hole = vec![Vec::new()];
    scan(
        &[
            edges[0],
            edges[1],
            ([0.25, 1., 0.25, 0.], Segment::Line),
            ([2.75, 0., 2.75, 1.], Segment::Line),
        ],
        false,
        &mut hole,
    )
    .unwrap();
    assert!(hole[0].is_empty());
}

#[test]
fn partial_row_scales_edge_alpha_once() {
    let edges = [
        ([0.25, 0., 0.25, 0.5], Segment::Line),
        ([2.75, 0.5, 2.75, 0.], Segment::Line),
    ];
    let mut rows = vec![Vec::new()];
    scan(&edges, false, &mut rows).unwrap();
    assert_eq!(rows[0], [[0, 1, 96], [1, 2, 128], [2, 3, 96]]);
}

#[test]
fn run_alpha_is_snapped_once_after_accumulation() {
    let mut row = Vec::new();
    flush(
        &[[0, 2, 7], [1, 2, 1], [2, 4, 247], [3, 4, 1]],
        &mut Vec::new(),
        &mut row,
    );
    assert_eq!(row, [[1, 2, 8], [2, 3, 247], [3, 4, 255]]);
}

#[test]
fn direct_rows_bypass_run_alpha_snapping() {
    let edges = [
        ([0.984375, 0., 0.984375, 1.], Segment::Line),
        ([2.96875, 1., 2.96875, 0.], Segment::Line),
    ];
    let mut rows = vec![Vec::new()];
    scan(&edges, true, &mut rows).unwrap();
    assert_eq!(rows[0], [[0, 1, 4], [1, 2, 255], [2, 3, 248]]);
}
