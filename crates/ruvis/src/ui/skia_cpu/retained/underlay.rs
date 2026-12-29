//! Only retain tiles under foreground ink. A tile with no entry has never
//! been written by an overlay since the last base rebuild, so the current
//! target is still a valid source for a newly moved overlay.
use super::{Command, Rect};
use std::{vec, vec::Vec};

const W: usize = 16;
const H: usize = 8;
const LEN: usize = W * H;
#[derive(Default)]
pub(super) struct Underlay {
    offsets: Vec<u32>,
    data: Vec<u32>,
}
impl Underlay {
    pub(super) fn bytes(&self) -> usize {
        (self.offsets.capacity() + self.data.capacity()) * 4
    }
    pub(super) fn extend(
        &mut self,
        src: &[u32],
        width: usize,
        view: Rect,
        commands: &[Command],
        limit: usize,
    ) -> bool {
        if self.bytes() > limit {
            return false;
        }
        let cols = width.div_ceil(W);
        let height = src.len() / width;
        let count = cols * height.div_ceil(H);
        if count * 4 > limit {
            return false;
        }
        if self.offsets.is_empty() {
            self.offsets = vec![0; count];
        }
        let mut extra = Vec::new();
        for cmd in commands.iter().filter(|x| !x.base) {
            let Some(area) = view.intersection(cmd.area) else {
                continue;
            };
            let [l, t, r, b] = area.edges().map(|x| x as usize);
            for y in t / H..b.div_ceil(H) {
                for x in l / W..r.div_ceil(W) {
                    let slot = &mut self.offsets[y * cols + x];
                    if *slot != 0 {
                        continue;
                    }
                    let offset = self.data.len() + LEN * extra.len();
                    if (count + offset + LEN) * 4 > limit {
                        return false;
                    }
                    *slot = offset as u32 + 1;
                    extra.push((x * W, y * H));
                }
            }
        }
        let mut first = self.data.len();
        self.data.reserve_exact(extra.len() * LEN);
        self.data.resize(first + extra.len() * LEN, 0);
        for (x, y) in extra {
            let n = W.min(width - x);
            for line in y..(y + H).min(height) {
                let dst = first + (line - y) * W;
                let from = line * width + x;
                self.data[dst..dst + n].copy_from_slice(&src[from..from + n]);
            }
            first += LEN;
        }
        self.bytes() <= limit
    }
    pub(super) fn restore(&self, dst: &mut [u32], width: usize, area: Rect) {
        let cols = width.div_ceil(W);
        let [l, t, r, b] = area.edges().map(|x| x as usize);
        for y in t..b {
            let mut x = l;
            while x < r {
                let next = r.min(x + W - x % W);
                let pos = self.offsets[y / H * cols + x / W];
                if pos != 0 {
                    let src = pos as usize - 1 + y % H * W + x % W;
                    dst[y * width + x..y * width + next]
                        .copy_from_slice(&self.data[src..src + (next - x)]);
                }
                x = next;
            }
        }
    }
}
