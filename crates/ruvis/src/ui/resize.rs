use super::*;

/// Axes that can be resized from a multiline editor's corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResizeMode {
    /// No resize grip.
    #[default]
    None,
    /// Change width only.
    Horizontal,
    /// Change height only.
    Vertical,
    /// Change either dimension.
    Both,
}

#[derive(Default)]
pub(super) struct UserSize {
    width: Option<f32>,
    height: Option<f32>,
}
impl UserSize {
    pub(super) fn apply(&self, style: &mut Style) {
        if let Some(w) = self.width {
            style.size.width = taffy::Dimension::length(w);
        }
        if let Some(h) = self.height {
            style.size.height = taffy::Dimension::length(h);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub(super) node: Handle,
    start: [i32; 2],
    size: [f32; 2],
    mode: ResizeMode,
}

impl Scene {
    /// Set the grip axes after mounting a multiline editor. Changing mode
    /// leaves the user's selected dimensions intact.
    pub fn set_resize(&mut self, h: Handle, mode: ResizeMode) -> Result<(), Error> {
        self.check(h)?;
        let e = self
            .nodes
            .get_mut(&h.1)
            .unwrap()
            .editor
            .as_mut()
            .filter(|e| e.multi)
            .ok_or(Error::Invalid)?;
        if e.resize != mode {
            e.resize = mode;
            self.invalidate_style(h);
        }
        Ok(())
    }

    /// Last resolved logical border-box dimensions after a user resize.
    pub fn resized_size(&self, h: Handle) -> Option<[f32; 2]> {
        let size = &self.editor(h)?.user_size;
        size.width.or(size.height)?;
        let [_, _, w, h] = self.layout_bounds(h).ok()??;
        Some([w, h])
    }

    pub(super) fn start_resize(&self, x: i32, y: i32) -> Option<Drag> {
        let node = self.hit_test(x, y)?;
        let mode = self.editor(node)?.resize;
        if mode == ResizeMode::None || self.nodes[&node.1].disabled {
            return None;
        }
        let [u, v] = self.local_point(node, x, y)?;
        let layout = self.layout.layout(node.1).ok()?;
        let mut w = layout.size.width;
        let h = layout.size.height;
        let dx = (w - layout.border.right) * self.scale - u;
        let dy = (h - layout.border.bottom) * self.scale - v;
        let hit = 15. * self.scale;
        if !(0. ..hit).contains(&dx) || !(0. ..hit).contains(&dy) {
            return None;
        }
        if self.layout.style(node.1).ok()?.box_sizing == taffy::BoxSizing::ContentBox {
            let edges = layout.padding + layout.border;
            w = (w - edges.left - edges.right).max(0.);
        }
        Some(Drag {
            node,
            start: [x, y],
            size: [w, self.height_dimension(node)],
            mode,
        })
    }

    pub(super) fn drag_resize(&mut self, drag: Drag, x: i32, y: i32) {
        let h = drag.node;
        if !self.input_scope(h) || self.nodes[&h.1].disabled || self.hidden(h) {
            return;
        }
        let p = self.unmap_pixel(h, x, y);
        let start = self.unmap_pixel(h, drag.start[0], drag.start[1]);
        let Some(e) = self.nodes.get_mut(&h.1).unwrap().editor.as_mut() else {
            return;
        };
        if e.resize != drag.mode {
            return;
        }
        if matches!(e.resize, ResizeMode::Horizontal | ResizeMode::Both)
            && (p.x != start.x || e.user_size.width.is_some())
        {
            e.user_size.width = Some((drag.size[0] + (p.x - start.x) / self.scale).max(0.));
        }
        if matches!(e.resize, ResizeMode::Vertical | ResizeMode::Both)
            && (p.y != start.y || e.user_size.height.is_some())
        {
            e.user_size.height = Some((drag.size[1] + (p.y - start.y) / self.scale).max(0.));
        }
        let style = self.layout.style(h.1).unwrap().clone();
        self.apply(vec![Change::Layout(h, Box::new(style))])
            .unwrap();
    }
}

// Two one-pixel diagonal strokes with a light bevel. Work in physical
// pixel centers relative to the padding corner, before layer composition.
pub(super) fn paint_grip(layer: &mut Pixmap, scale: f32, border: taffy::Rect<f32>) {
    let w = layer.width() as usize;
    let right = w.saturating_sub((border.right * scale).round() as usize);
    let bottom = (layer.height() as usize).saturating_sub((border.bottom * scale).round() as usize);
    let reach = (10. * scale).ceil() as usize;
    for y in 0..bottom.min(reach) {
        for x in 0..right.min(reach) {
            let sum = (x + y + 1) as f32 / scale;
            let span = (x as f32 - y as f32) / scale;
            let pixel = &mut layer.pixels_mut()[(bottom - 1 - y) * w + right - 1 - x];
            for center in [7., 11.] {
                for (offset, ink) in [(0., 0), (-1., 153)] {
                    if (sum - center - offset).abs() > std::f32::consts::FRAC_1_SQRT_2
                        || span > center + offset - 4.
                        || span <= -(center + offset - 4.)
                    {
                        continue;
                    }
                    let mix = |v: u8, base: u8| base + ((v as u16 * 2 + 2) / 5) as u8;
                    *pixel = resvg::tiny_skia::PremultipliedColorU8::from_rgba(
                        mix(pixel.red(), ink),
                        mix(pixel.green(), ink),
                        mix(pixel.blue(), ink),
                        mix(pixel.alpha(), 153),
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taffy::prelude::length;

    fn area(scale: u32) -> (Scene, Handle, Style) {
        let mut scene = Scene::new(200 * scale, 120 * scale, scale as f32).unwrap();
        let style = Style {
            size: Size {
                width: length(90.),
                height: length(50.),
            },
            box_sizing: taffy::BoxSizing::ContentBox,
            border: taffy::Rect::length(1.),
            padding: taffy::Rect::length(4.),
            ..Default::default()
        };
        let h = scene
            .append(
                scene.root(),
                style.clone(),
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        scene.text_area(h, "Notes", "").unwrap();
        scene.render().unwrap();
        (scene, h, style)
    }

    #[test]
    fn resize_drag_axes_content_box_and_style_refresh() {
        for k in [1, 2] {
            for (mode, expected) in [
                (ResizeMode::Both, Some([124., 76.])),
                (ResizeMode::Horizontal, Some([124., 60.])),
                (ResizeMode::Vertical, Some([100., 76.])),
                (ResizeMode::None, None),
            ] {
                let (mut scene, h, style) = area(k);
                if mode != ResizeMode::Both {
                    scene.set_resize(h, mode).unwrap();
                }
                scene.render().unwrap();
                let ink = scene
                    .pixels()
                    .iter()
                    .filter(|&&p| p == 0x666666 || p == 0xc2c2c2)
                    .count();
                assert_eq!(
                    ink,
                    match (mode, k) {
                        (ResizeMode::None, _) => 0,
                        (_, 1) => 10,
                        _ => 60,
                    }
                );
                let s = k as i32;
                scene.dispatch(Input::Down(95 * s, 55 * s));
                scene.pointer_move(119 * s, 71 * s);
                scene.render().unwrap();
                assert_eq!(scene.resized_size(h), expected);
                scene.dispatch(Input::Up(119 * s, 71 * s));
                scene.pointer_move(150 * s, 90 * s);
                scene
                    .apply(vec![Change::Layout(h, Box::new(style))])
                    .unwrap();
                scene.render().unwrap();
                assert_eq!(scene.resized_size(h), expected);
            }
        }
    }

    #[test]
    fn resize_grip_preserves_previous_focus() {
        for k in [1, 2] {
            let mut scene = Scene::new(260 * k, 340 * k, k as f32).unwrap();
            let root = scene.root();
            let layout = Style {
                flex_direction: taffy::FlexDirection::Column,
                gap: Size {
                    width: length(8.),
                    height: length(8.),
                },
                padding: taffy::Rect::length(12.),
                ..Default::default()
            };
            scene
                .apply(vec![Change::Layout(root, Box::new(layout))])
                .unwrap();
            let handles = [
                ResizeMode::Both,
                ResizeMode::None,
                ResizeMode::Horizontal,
                ResizeMode::Vertical,
            ]
            .map(|mode| {
                let style = Style {
                    size: Size {
                        width: length(164.),
                        height: length(48.),
                    },
                    border: taffy::Rect::length(1.),
                    padding: taffy::Rect::length(4.),
                    ..Default::default()
                };
                let h = scene
                    .append(root, style, Visual::Panel(Ink::Rgb(0xffffff), 0.))
                    .unwrap();
                scene.text_area(h, "Field", "").unwrap();
                if mode != ResizeMode::Both {
                    scene.set_resize(h, mode).unwrap();
                }
                h
            });
            scene.render().unwrap();
            for (i, h) in handles.into_iter().enumerate() {
                let [l, t, w, b] = scene.layout_bounds(h).unwrap().unwrap();
                let s = k as i32;
                let x = (l + w - 4.) as i32 * s;
                let y = (t + b - 4.) as i32 * s;
                scene.dispatch(Input::Down(x, y));
                scene.pointer_move(x + 12 * s, y + 6 * s);
                scene.render().unwrap();
                scene.pointer_move(x + 24 * s, y + 12 * s);
                scene.dispatch(Input::Up(x + 24 * s, y + 12 * s));
                scene.render().unwrap();
                assert_eq!(scene.focused(), (i > 0).then_some(handles[1]));
                let [_, _, w, b] = scene.layout_bounds(h).unwrap().unwrap();
                assert_eq!(
                    [w, b],
                    [[188., 60.], [164., 48.], [188., 48.], [164., 60.]][i]
                );
            }
        }
    }

    #[cfg(all(
        feature = "gles",
        any(windows, target_os = "macos", target_os = "linux")
    ))]
    #[test]
    #[ignore = "requires Windows ANGLE D3D11"]
    fn resize_grip_matches_angle() {
        for k in [1, 2] {
            let (mut scene, h, _) = area(k);
            for mode in [ResizeMode::Both, ResizeMode::None] {
                scene.set_resize(h, mode).unwrap();
                scene.render().unwrap();
                let reference = scene.pixels().to_vec();
                scene.render_angle().unwrap();
                assert!(scene.pixels() == reference);
            }
        }
    }

    #[test]
    fn resize_cancel_and_removal_release_drag() {
        let (mut scene, h, _) = area(1);
        scene.dispatch(Input::Down(95, 55));
        scene.dispatch(Input::Cancel);
        scene.pointer_move(115, 75);
        assert_eq!(scene.resized_size(h), None);
        scene.dispatch(Input::Down(95, 55));
        scene.remove(h).unwrap();
        scene.pointer_move(115, 75);
        assert_eq!(scene.set_resize(h, ResizeMode::None), Err(Error::Stale));
    }
}
