#![cfg(feature = "ui-core")]

use ruvis::ui::{taffy::prelude::*, *};

fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(y),
            ..auto()
        },
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}

#[test]
fn rounded_text_background_and_panel_share_their_silhouette() {
    for k in [1., 1.25, 2.] {
        let render = |as_text| {
            let mut scene = Scene::new((32. * k) as u32, (32. * k) as u32, k).unwrap();
            let ink = Ink::Rgb(0x0f6cbd);
            let visual = if as_text {
                Visual::Text(String::new(), 14., 400, ink)
            } else {
                Visual::Panel(ink, 10000.)
            };
            let item = scene
                .append(scene.root(), at(8., 4., 4., 20.), visual)
                .unwrap();
            if as_text {
                scene.set_text_background(item, Some(ink)).unwrap();
            }
            scene
                .set_decoration(
                    item,
                    Decoration {
                        radii: [10000.; 4],
                        ..Default::default()
                    },
                )
                .unwrap();
            scene.render().unwrap();
            scene.pixels().to_vec()
        };
        let panel = render(false);
        assert!(panel.iter().any(|v| v & 0xffffff == 0x0f6cbd));
        assert!(render(true) == panel);
    }
}

fn frame(k: f32, colors: [u32; 4]) -> (Scene, Handle) {
    let mut scene = Scene::new((192. * k) as u32, (128. * k) as u32, k).unwrap();
    let mut style = at(20., 20., 92., 52.);
    style.border = Rect::length(4.);
    let h = scene
        .append(scene.root(), style, Visual::Panel(Ink::Rgb(0x777777), 0.))
        .unwrap();
    scene
        .set_border_colors(h, Some(colors.map(Ink::Rgb)))
        .unwrap();
    scene.render().unwrap();
    (scene, h)
}

#[test]
fn non_square_opaque_fan_keeps_the_backing_out_and_replays_in_place() {
    for k in [1., 1.25, 1.5, 2.] {
        let colors = [0xff0000, 0x00ff00, 0x0000ff, 0x00ffff];
        let (mut s, h) = frame(k, colors);
        let left = (20. * k) as usize;
        let width = (192. * k) as usize;
        let pixel = |x, y| s.pixels()[width * y + x];
        // Cyan over red. The center of the shared diagonal is half
        // covered, and the original opaque backing cannot show through.
        for i in 0..(4. * k) as usize {
            assert_eq!(pixel(left + i, left + i), 0x7f8080);
        }
        for (x, y, expected) in [
            (60., 20., colors[0]),
            (111., 40., colors[1]),
            (60., 71., colors[2]),
            (20., 40., colors[3]),
            (60., 40., 0x777777),
        ] {
            assert_eq!(pixel((x * k) as usize, (y * k) as usize), expected);
        }
        let next = [0x918141, 0x602318, 0x345678, 0x112245];
        s.set_border_colors(h, Some(next.map(Ink::Rgb))).unwrap();
        let [l, t, r, b] = s.render().unwrap().damage.unwrap().edges();
        assert!(l > 0 && t > 0 && r < width as i32 && b < (128. * k) as i32);
        assert_eq!(s.pixels(), frame(k, next).0.pixels());
    }
}

#[test]
fn mirrored_translucent_rim_has_one_silhouette_at_nonzero_origin() {
    for k in [1., 1.5, 2.] {
        let stride = (144. * k) as usize;
        let mut scene = Scene::new(stride as u32, (92. * k) as u32, k).unwrap();
        let mut style = at(28., 12., 84., 32.);
        style.border = Rect::length(2.);
        let h = scene
            .append(
                scene.root(),
                style,
                Visual::Panel(Ink::Rgba(0x33669970), 14.),
            )
            .unwrap();
        scene
            .set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgba(0xaa2244ad)),
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        let (x, y) = ((28. * k) as usize, (12. * k) as usize);
        let (w, h) = ((84. * k) as usize, (32. * k) as usize);
        let at = |i, j| scene.pixels()[(y + j) * stride + x + i];
        assert_ne!(at(w / 2, 0), at(w / 2, h / 2));
        for i in 0..w / 2 {
            for j in 0..h / 2 {
                let expected = at(i, j);
                assert_eq!(expected, at(w - 1 - i, j));
                assert_eq!(expected, at(i, h - 1 - j));
                assert_eq!(expected, at(w - 1 - i, h - 1 - j));
            }
        }
    }
}
