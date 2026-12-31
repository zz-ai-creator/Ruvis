//! Partition only dense, flat CPU replays. Workers borrow disjoint rows
//! until presentation and share no Scene, mutable canvas or font manager.
use super::*;

const MIN_ITEMS: usize = 3072;
const MAX_LANES: usize = 4;

struct Item<'a> {
    primitive: Primitive<'a>,
    area: Rect,
}

fn cuts(items: &[Item<'_>], height: i32, lanes: usize) -> Option<Vec<i32>> {
    // An integer clip across a rounded edge can perturb Skia's analytic AA.
    // Cut only at boundaries outside every curved primitive and its masks.
    let mut blocked = vec![0i32; height as usize + 1];
    for item in items {
        let p = &item.primitive;
        // A lane boundary must not separate a partially covered edge
        // from its first interior pixel after damage expansion.
        if let Body::Panel([_, top, _, bottom], _) = p.body {
            for (edge, cut) in [(top, top.ceil() as i32), (bottom, bottom.floor() as i32)] {
                if edge.fract() != 0. && cut > 0 && cut < height {
                    blocked[cut as usize] += 1;
                    blocked[cut as usize + 1] -= 1;
                }
            }
        }
        if !p.clips.is_empty() || matches!(p.body, Body::Panel(_, radii) if radii != [0.;4]) {
            let [_, t, _, b] = p.clip.edges();
            let lo = t.saturating_add(1).max(0);
            let hi = b.min(height);
            if lo < hi {
                blocked[lo as usize] += 1;
                blocked[hi as usize] -= 1;
            }
        }
    }
    let mut level = 0;
    for count in &mut blocked {
        level += *count;
        *count = level;
    }
    let mut lines = vec![0];
    let step = height / lanes as i32;
    for lane in 1..lanes as i32 {
        let y = step * lane;
        let cut = (0..=step / 3)
            .flat_map(|d| [y - d, y + d])
            .find(|&row| blocked[row as usize] == 0)?;
        lines.push(cut);
    }
    lines.push(height);
    Some(lines)
}

fn replay(dst: &mut [u32], stride: usize, y: i32, items: &[Item<'_>], parts: &[Rect]) -> bool {
    let h = (dst.len() / stride) as i32;
    let local = Rect::new(0, 0, stride as i32, h).unwrap();
    let band = Rect::new(0, y, stride as i32, y + h).unwrap();
    draw(dst, stride, local, |c| {
        // clip_region uses device pixels and ignores the canvas transform.
        let mut clip = sk::Region::new();
        for r in parts {
            let [l, t, x, b] = r.edges();
            clip.op_rect(
                sk::IRect::new(l, t - y, x, b - y),
                sk::region::RegionOp::Union,
            );
        }
        c.clip_region(&clip, None);
        c.translate((0., -y as f32));
        for item in items {
            if band.intersection(item.area).is_some() {
                item.primitive.play(c);
            }
        }
    })
}

/// Replay an opaque frame's ordered suffix of primitive draws. The caller
/// keeps the serial path for partial updates, filters and small lists.
pub(super) fn submit(
    pixels: &mut [u32],
    viewport: Rect,
    list: &[Command],
    parts: &[Rect],
    background: sk::Color,
    stats: &mut Stats,
) -> Result<bool, Error> {
    let [_, _, w, h] = viewport.edges();
    if list.len() < MIN_ITEMS || !(128..=16384).contains(&h) || list.len() > 1 << 18 || w > 16384 {
        return Ok(false);
    }
    let first = list
        .iter()
        .rposition(|op| matches!(op.recording, Recording::Picture(_)))
        .map_or(0, |i| i + 1);
    let (prefix, suffix) = list.split_at(first);
    if suffix.len() < MIN_ITEMS {
        return Ok(false);
    }
    let mut items = Vec::with_capacity(suffix.len());
    let mut counts = [0; 2];
    let mut painted = 0;
    for op in suffix {
        let hits = parts
            .iter()
            .filter(|r| r.intersection(op.area).is_some())
            .count();
        if hits == 0 {
            continue;
        }
        let primitive = op.primitive();
        counts[usize::from(matches!(primitive.body, Body::Label(..)))] += 1;
        painted += hits;
        items.push(Item {
            primitive,
            area: op.area,
        });
    }
    if items.len() < MIN_ITEMS {
        return Ok(false);
    }
    let lanes = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_LANES)
        .min(items.len() / 1024);
    if lanes < 2 {
        return Ok(false);
    }
    let Some(lines) = cuts(&items, h, lanes) else {
        return Ok(false);
    };
    let stride = w as usize;
    if !draw(pixels, stride, viewport, |c| {
        clip_damage(c, parts);
        c.clear(background);
        for op in prefix {
            let hits = parts
                .iter()
                .filter(|r| r.intersection(op.area).is_some())
                .count();
            if hits > 0 {
                op.play(c, stats);
                stats.painted += hits - 1;
            }
        }
    }) {
        return Err(Error::Surface);
    }
    let jobs = &items[..];
    let success = std::thread::scope(|scope| {
        let mut rows = pixels;
        let mut workers = Vec::with_capacity(lanes - 1);
        for pair in lines.windows(2).take(lanes - 1) {
            let y = pair[0];
            let (dst, rest) = rows.split_at_mut((pair[1] - y) as usize * stride);
            rows = rest;
            let worker = std::thread::Builder::new()
                .spawn_scoped(scope, move || replay(dst, stride, y, jobs, parts));
            let Ok(handle) = worker else { return false };
            workers.push(handle);
        }
        let mut ok = replay(rows, stride, lines[lanes - 1], jobs, parts);
        for worker in workers {
            ok &= worker.join().unwrap_or(false);
        }
        ok
    });
    if !success {
        return Err(Error::Surface);
    }
    stats.skia_draws[0] += counts[0];
    stats.skia_draws[1] += counts[1];
    stats.painted += painted;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(top: i32, bottom: i32, radius: f32) -> Item<'static> {
        let area = Rect::new(0, top, 100, bottom).unwrap();
        Item {
            primitive: Primitive {
                clip: area,
                clips: &[],
                color: sk::Color::BLACK,
                body: Body::Panel(area.edges().map(|v| v as f32), [radius; 4]),
            },
            area,
        }
    }

    #[test]
    fn cuts_do_not_bisect_curves_even_when_overlapping() {
        let scene = [panel(0, 128, 0.), panel(60, 70, 4.), panel(63, 69, 3.)];
        assert_eq!(cuts(&scene, 128, 2), Some(vec![0, 60, 128]));
        assert!(cuts(&[panel(10, 100, 2.)], 128, 2).is_none());
    }

    #[test]
    fn fractional_faces_keep_their_interior_pixel() {
        for (top, bottom) in [(63.75, 100.), (20., 64.25)] {
            let mut item = panel(0, 128, 0.);
            item.primitive.body = Body::Panel([0., top, 100., bottom], [0.; 4]);
            assert_eq!(cuts(&[item], 128, 2), Some(vec![0, 63, 128]));
        }
    }
    #[test]
    fn touching_boundaries_can_share_a_cut() {
        let scene = [panel(0, 64, 3.), panel(64, 128, 3.)];
        assert_eq!(cuts(&scene, 128, 2), Some(vec![0, 64, 128]));
    }
}
