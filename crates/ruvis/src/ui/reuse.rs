use super::*;

type Stamp = (Handle, [i32; 4], [i32; 4], f32);
pub(super) struct Slide {
    pub viewport: Rect,
    h: Handle,
    body: Rect,
    dy: i32,
    thumb: Option<Rect>,
    before: Vec<Stamp>,
}

fn shifted(rect: Rect, dy: i32) -> [i32; 4] {
    let [a, b, c, d] = rect.edges();
    [a, b.saturating_sub(dy), c, d.saturating_sub(dy)]
}

impl Scene {
    // Restrict reuse to a clean, untransformed, vertical software viewport.
    pub(super) fn plan_slide(&self, h: Handle, distance: f64, old: Option<Rect>) -> Option<Slide> {
        let view = self.nodes[&h.1].draw?;
        let [l, t, r, b] = view.clip.edges();
        let delta = distance * f64::from(self.scale);
        if delta.fract() != 0.
            || delta == 0.
            || delta.abs() >= f64::from(b - t) / 2.
            || view.bounds != view.clip
        {
            return None;
        }
        let thumb = old;
        let body = Rect::new(l, t, thumb.map_or(r, |bar| l + bar.edges()[0]), b)?;
        if thumb.is_some() && body.edges()[2] >= r {
            return None;
        }
        let dy = delta as i32;
        let src = Rect::new(l, t + dy.max(0), body.edges()[2], b + dy.min(0))?;
        let before = self.slide_content(&self.list, h, body, src, dy)?;
        Some(Slide {
            viewport: view.clip,
            h,
            body,
            dy,
            thumb,
            before,
        })
    }

    fn slide_content(
        &self,
        list: &[Draw],
        h: Handle,
        body: Rect,
        overlap: Rect,
        dy: i32,
    ) -> Option<Vec<Stamp>> {
        if !self.effects.is_empty()
            || !self.popup.is_empty()
            || self.hint.is_some()
            || !self.surfaces.is_empty()
            || self.rows.contains_key(&h)
            || self.grids.contains_key(&h)
        {
            return None;
        }
        let at = list.iter().position(|d| d.node == h)?;
        let end = self.nodes[&h.1].end;
        let viewport = list[at].clip;
        let mut result = Vec::new();
        for (i, d) in list.iter().enumerate() {
            let n = &self.nodes[&d.node.1];
            let moving = i > at && i < end;
            if n.shadow_clip
                .and_then(|r| r.intersection(viewport))
                .is_some()
            {
                return None;
            }
            let Some(clip) = d.clip.intersection(viewport) else {
                continue;
            };
            if n.transformed
                || n.paint_shift != 0.
                || n.gradient.is_some()
                || n.radial_mask.is_some()
                || n.clip_radius != 0.
                || n.native
                || n.opacity != 1.
                || n.has_editor()
                || n.indicator.is_some()
                || n.inset_outline.is_some()
                || !n.inset_shadows.is_empty()
                || self.draws_focus_ring(d.node)
                || (i != at && self.scrolls.contains_key(&d.node))
            {
                return None;
            }
            if moving {
                if clip.intersection(body) != Some(clip) || n.grid_box.is_some() || n.flow.is_some()
                {
                    return None;
                }
                if let Some(c) = clip.intersection(overlap) {
                    let phase = (n.layout_bounds[1] + 0.5).floor() * self.scale;
                    result.push((
                        d.node,
                        shifted(d.bounds, dy),
                        shifted(c, dy),
                        phase - phase.round(),
                    ));
                }
                continue;
            }
            if n.clip_children && n.end > at && i <= at && self.child_mask(d.node).is_some() {
                return None;
            }
            match n.visual {
                Visual::Empty => (),
                Visual::Panel(_, 0.)
                    if i <= at
                        && clip == viewport
                        && n.decoration == Decoration::default()
                        && n.border_colors.is_none() => {}
                #[cfg(windows)]
                Visual::Text(..) if !n.text_border() && n.selected_text.is_none() => {
                    let [x, y, _, _] = d.bounds.edges();
                    let [a, b, _] = n.text_insets.map(|v| (v * self.scale).round() as i32);
                    // A cached fallback pixmap is clipped to the raster box.
                    // LCD ink instead uses its own coverage, including overhangs.
                    if let Some(layer) = &n.lcd_layer {
                        if layer.intersects(clip, [x + a, y + b]) {
                            return None;
                        }
                    } else if n.layer.is_none() || d.bounds.intersection(clip).is_some() {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        (!result.is_empty()).then_some(result)
    }

    pub(super) fn try_slide(
        &mut self,
        commands: &[Draw],
        s: &Slide,
        stats: &mut Stats,
        resources: &mut backend::Software,
    ) -> Result<bool, Error> {
        let Some(view) = self.nodes.get(&s.h.1).and_then(|n| n.draw) else {
            return Ok(false);
        };
        let [None, thumb] = self.scrollbars(s.h) else {
            return Ok(false);
        };
        if view.clip != s.viewport
            || view.bounds != s.viewport
            || s.thumb.map(|v| v.edges()[0]) != thumb.map(|v| v.edges()[0])
        {
            return Ok(false);
        }
        let [l, t, r, b] = s.body.edges();
        let dy = s.dy;
        let target = Rect::new(l, t - dy.min(0), r, b - dy.max(0)).unwrap();
        let Some(after) = self.slide_content(commands, s.h, s.body, target, 0) else {
            return Ok(false);
        };
        let [_, mut top, _, mut bottom] = target.edges();
        // A label can be culled when its layout box exits the viewport
        // even though the ancestor clip extends into the retained band.
        // Repair only those edge bands. Check the remaining order exactly.
        if s.before != after {
            // Edge repair uses membership checks in both directions. Bound
            // their cost on dense scenes. Equal command streams stay linear.
            if s.before.len().max(after.len()) > 512 {
                return Ok(false);
            }
            let start = top;
            let end = bottom;
            for cmd in s
                .before
                .iter()
                .filter(|c| !after.contains(c))
                .chain(after.iter().filter(|c| !s.before.contains(c)))
            {
                let [_, y, _, z] = cmd.2;
                if y == start {
                    top = top.max(z);
                } else if z == end {
                    bottom = bottom.min(y);
                } else {
                    return Ok(false);
                }
            }
            if bottom - top < (b - t) / 2
                || !s
                    .before
                    .iter()
                    .filter(|c| c.2[1] < bottom && c.2[3] > top)
                    .eq(after.iter().filter(|c| c.2[1] < bottom && c.2[3] > top))
            {
                return Ok(false);
            }
        }
        let stride = self.width as usize;
        for k in 0..bottom - top {
            let y = if dy > 0 { top + k } else { bottom - 1 - k };
            let src = (y + dy) as usize * stride + l as usize;
            self.pixels.copy_within(
                src..src + (r - l) as usize,
                y as usize * stride + l as usize,
            );
        }
        for strip in [Rect::new(l, t, r, top), Rect::new(l, bottom, r, b)]
            .into_iter()
            .flatten()
        {
            self.paint(commands, strip, stats, resources)?;
        }
        stats.regions.push(s.body);
        if let (Some(thumb), Some(old)) = (thumb, s.thumb)
            && thumb != old
        {
            let [x, y, u, v] = thumb.bounding_box(old).edges();
            let bars = Rect::new(l + x, t + y, l + u, t + v).unwrap();
            self.paint(commands, bars, stats, resources)?;
            stats.regions.push(bars);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taffy::style_helpers::length;

    fn fixture() -> (Scene, Handle, Handle) {
        let mut s = Scene::new(160, 100, 1.).unwrap();
        let style = |w, h| taffy::Style {
            size: taffy::geometry::Size {
                width: length(w),
                height: length(h),
            },
            flex_direction: taffy::FlexDirection::Column,
            flex_shrink: 0.,
            ..Default::default()
        };
        let h = s
            .append(s.root(), style(160., 100.), Visual::Empty)
            .unwrap();
        let mut row = h;
        for i in 0..25 {
            let r = s
                .append(
                    h,
                    style(150., 20.),
                    Visual::Panel(Ink::Rgb(0x121212 + i * 0x030405), 0.),
                )
                .unwrap();
            if i == 6 {
                row = r;
            }
        }
        s.scroll_area(h, 500.).unwrap();
        s.scroll_axes(h, false, true).unwrap();
        s.render().unwrap();
        (s, h, row)
    }
    fn check(s: &mut Scene) {
        let actual = s.pixels().to_vec();
        s.damage.reset(Rect::new(0, 0, 160, 100).unwrap());
        s.render().unwrap();
        assert!(actual == s.pixels(), "scroll differs from full repaint");
    }
    #[test]
    fn slide_without_bars_matches_repaint() {
        let (mut s, h, _) = fixture();
        s.scroll_axes(h, false, false).unwrap();
        s.render().unwrap();
        for y in [7., 14., 4., 0.] {
            s.scroll_to(h, y).unwrap();
            assert!(s.damage.motion.is_some());
            s.render().unwrap();
            check(&mut s);
        }
    }
    #[test]
    fn slide_both_directions_matches_repaint() {
        let (mut s, h, _) = fixture();
        for y in [7., 14., 29., 17., 4., 0.] {
            s.scroll_to(h, y).unwrap();
            let stats = s.render().unwrap();
            assert_eq!(stats.regions[0].edges(), [0, 0, 154, 100]);
            check(&mut s);
        }
    }
    #[test]
    fn slide_rejects_fractional_large_and_mixed_changes() {
        let (mut s, h, row) = fixture();
        for y in [0.25, 100., 107.] {
            s.scroll_to(h, y).unwrap();
            if y == 107. {
                s.apply(vec![Change::Visual(
                    row,
                    Visual::Panel(Ink::Rgb(0x123456), 0.),
                )])
                .unwrap();
            }
            let stats = s.render().unwrap();
            assert_eq!(stats.regions[0].edges(), [0, 0, 160, 100]);
            check(&mut s);
        }
    }

    #[test]
    fn fixed_overlay_prevents_slide() {
        let (mut s, h, _) = fixture();
        let style = taffy::Style {
            position: taffy::Position::Absolute,
            size: taffy::geometry::Size {
                width: length(30.),
                height: length(12.),
            },
            ..Default::default()
        };
        s.append(s.root(), style, Visual::Panel(Ink::Rgb(0xfedcba), 0.))
            .unwrap();
        s.render().unwrap();
        s.scroll_to(h, 8.).unwrap();
        let stats = s.render().unwrap();
        assert_eq!(stats.regions[0].edges(), [0, 0, 160, 100]);
        check(&mut s);
    }

    #[test]
    fn repeated_moves_before_render_cancel_the_plan() {
        let (mut s, h, _) = fixture();
        s.scroll_to(h, 7.).unwrap();
        s.scroll_to(h, 14.).unwrap();
        let stats = s.render().unwrap();
        assert_eq!(stats.regions[0].edges(), [0, 0, 160, 100]);
        check(&mut s);
    }
}
