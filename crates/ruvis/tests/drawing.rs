#![cfg(feature = "ui")]
use ruvis::ui::{
    resources::{FillRule, PathBuilder},
    taffy::prelude::*,
    *,
};
fn box_path(x: f32, y: f32, w: f32, h: f32) -> resources::Path {
    let mut p = PathBuilder::new();
    p.move_to(x, y);
    p.line_to(x + w, y);
    p.line_to(x + w, y + h);
    p.line_to(x, y + h);
    p.close();
    p.finish().unwrap()
}
fn rect(x: f32, y: f32, w: f32, h: f32, ink: u32) -> Vector {
    Vector::path(
        box_path(x, y, w, h),
        Some((Ink::Rgb(ink), FillRule::Winding)),
        None,
    )
    .unwrap()
}
fn pixel(out: &drawing::Export, x: usize, y: usize) -> [u8; 4] {
    let i = (y * out.size()[0] as usize + x) * 4;
    out.pixels()[i..i + 4].try_into().unwrap()
}
fn scene(scale: f32) -> (Scene, Handle) {
    let mut s = Scene::new((384. * scale) as u32, (256. * scale) as u32, scale).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(384.),
                    height: length(256.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    (s, h)
}
#[test]
fn tangent_circle_does_not_repeat_the_last_column_in_the_next_export_tile() {
    for (edge, diameter) in [(256., 48.), (256., 120.), (512., 80.)] {
        let mut drawing = Drawing::new();
        let circle = Vector::ellipse(
            [edge - diameter, 0., diameter, diameter],
            Some(Ink::Rgb(0)),
            None,
        )
        .unwrap();
        drawing.set(1, Graphic::new(circle)).unwrap();
        let out = drawing
            .export([0., 0., edge + 16., diameter], 1., 0)
            .unwrap();
        // Chrome RGBA8 at the two pixel centers just inside the tangent.
        let mid = diameter as usize / 2;
        assert_eq!(pixel(&out, edge as usize - 2, mid)[3], 255);
        assert_eq!(pixel(&out, edge as usize - 1, mid)[3], 254);
        for row in 0..diameter as usize {
            assert_eq!(pixel(&out, edge as usize, row), [0; 4]);
        }
    }
}

#[test]
fn camera_preserves_anchor_and_rejects_singular() {
    let mut c = Camera::default();
    c.pan([-7., 12.]).unwrap();
    let p = c.unproject([53., 70.]);
    c.zoom_at([53., 70.], 3.).unwrap();
    assert_eq!(c.project(p), [53., 70.]);
    assert!(c.zoom_at(p, 0.).is_err());
    assert_eq!(c.zoom(), 3.);
    assert!(c.pan([f32::INFINITY, 0.]).is_err());
}
#[test]
fn inherited_matrix_and_hit() {
    for scale in [1., 1.25, 2.] {
        let (mut s, h) = scene(scale);
        let v = s
            .append(
                h,
                Style {
                    size: Size {
                        width: length(40.),
                        height: length(40.),
                    },
                    ..Default::default()
                },
                Visual::Vector(rect(0., 0., 40., 40., 0)),
            )
            .unwrap();
        s.control(v, "Shape", Role::Button).unwrap();
        s.set_matrix(h, Matrix::from_row(1., 0., 0.5, 1., 30., 20.))
            .unwrap();
        s.set_matrix(v, Matrix::from_translate(5., 0.)).unwrap();
        s.render().unwrap();
        assert_eq!(s.local_to_world(v, [10., 10.]), Some([50., 30.]));
        assert_eq!(s.world_to_local(v, [50., 30.]), Some([10., 10.]));
        assert_eq!(
            s.hit_test((50. * scale) as i32, (30. * scale) as i32),
            Some(v)
        );
        assert_eq!(s.hit_test(5, 5), None);
        assert!(s.set_matrix(h, Matrix::from_scale(0., 2.)).is_err());
        s.set_transform(h, Affine::default()).unwrap();
        s.render().unwrap();
        assert_eq!(s.local_to_world(v, [10., 10.]), Some([15., 10.]));
    }
}
#[test]
fn index_holes_clips_and_distance() {
    let mut p = PathBuilder::new();
    p.push_circle(50., 50., 48.);
    p.push_circle(50., 50., 22.);
    let ring = Vector::path(
        p.finish().unwrap(),
        Some((Ink::Rgb(0), FillRule::EvenOdd)),
        None,
    )
    .unwrap();
    assert!((ring.distance([50., 50.]) - 22.).abs() < 0.04);
    assert_eq!(rect(10., 10., 20., 10., 0).distance([20., 5.]), 5.);
    let mut d = Drawing::new();
    let mut g = Graphic::new(ring);
    g.transform = Matrix::from_translate(-100., -100.);
    g.clips
        .push((box_path(5., 0., 90., 100.), FillRule::Winding));
    g.clips
        .push((box_path(0., 0., 50., 100.), FillRule::Winding));
    d.set(7, g).unwrap();
    assert_eq!(d.hit([-50., -50.]), None);
    assert_eq!(d.hit([-85., -50.]), Some(7));
    assert_eq!(d.hit([-15., -50.]), None);
    assert!(d.intersecting([-55., -55., 10., 10.]).unwrap().is_empty());
    assert!(d.intersecting([-18., -53., 10., 10.]).unwrap().is_empty());
    assert_eq!(d.intersecting([-110., -52., 70., 4.]).unwrap(), [7]);
    assert_eq!(d.intersecting([-110., -110., 120., 120.]).unwrap(), [7]);
    let out = d.export([-100., -100., 100., 100.], 2., 0).unwrap();
    assert_eq!(pixel(&out, 30, 100)[3], 255);
    assert_eq!(pixel(&out, 166, 100)[3], 0);
}
#[test]
fn group_opacity_blend_and_chain() {
    let mut d = Drawing::new();
    let mut g = Graphic::new(rect(10., 10., 30., 30., 0xff0000));
    g.parts.push(rect(20., 10., 30., 30., 0xff0000));
    g.opacity = 0.5;
    d.set(2, g.clone()).unwrap();
    let out = d.export([0., 0., 64., 64.], 1., 0).unwrap();
    assert_eq!(pixel(&out, 16, 20), pixel(&out, 24, 20));
    assert_eq!(pixel(&out, 24, 20)[3], 128);
    d.set(1, Graphic::new(rect(0., 0., 64., 64., 0x00ff00)))
        .unwrap();
    g.opacity = 1.;
    g.blend = BlendMode::Multiply;
    d.set(2, g).unwrap();
    assert_eq!(
        pixel(&d.export([0., 0., 64., 64.], 1., 0).unwrap(), 24, 20),
        [0, 0, 0, 255]
    );
    assert_eq!(d.hit([24., 20.]), Some(2));
    d.remove(2);
    let mut g = Graphic::new(rect(2., 2., 6., 6., 0xff0000));
    g.effects = vec![
        Effect::Shadow([10., 0.], 0., Ink::Rgb(0x0000ff)),
        Effect::Shadow([0., 10.], 0., Ink::Rgb(0x0020ff)),
        Effect::ColorMatrix([
            0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 0., 1., 0.,
        ]),
    ];
    d.set(1, g).unwrap();
    let out = d.export([0., 0., 32., 32.], 1., 0).unwrap();
    assert_eq!(pixel(&out, 5, 5), [0, 0, 255, 255]);
    assert_eq!(pixel(&out, 15, 15), [255, 32, 0, 255]);
    assert_eq!(pixel(&out, 30, 30), [0; 4]);
    assert_eq!(
        Image::decode(&out.png().unwrap()).unwrap().intrinsic_size(),
        [32., 32.]
    );
}
fn art() -> Drawing {
    let mut d = Drawing::new();
    let mut g = Graphic::new(rect(110., 80., 164., 92., 0x004080));
    g.effects = vec![
        Effect::Blur(2.),
        Effect::Shadow([7., 6.], 1., Ink::Rgb(0x301040)),
    ];
    g.clips
        .push((box_path(80., 60., 190., 116.), FillRule::Winding));
    d.set(1, g).unwrap();
    d
}
#[test]
fn transparent_export_and_seams() {
    let d = art();
    let out = d.export([0., 0., 384., 256.], 2., 0).unwrap();
    let crop = d.export([100., 65., 184., 120.], 2., 0).unwrap();
    for y in 0..240 {
        for x in 0..368 {
            assert_eq!(pixel(&out, x + 200, y + 130), pixel(&crop, x, y), "{x} {y}")
        }
    }
    assert_eq!(pixel(&out, 0, 0), [0; 4]);
    assert!(pixel(&out, 220, 240)[3] > 0);
    assert!(d.export([0., 0., 10000., 10000.], 1., 0).is_err());
}
#[test]
fn local_updates_and_view_culling() {
    let (mut s, h) = scene(1.);
    let mut d = Drawing::new();
    let camera = Camera::default();
    let mut g = Graphic::new(rect(10., 10., 20., 20., 0xff0000));
    g.parts.push(rect(296., 28., 10., 10., 0x101010));
    d.set(0, g).unwrap();
    let part = rect(0., 0., 10., 10., 0);
    for i in 1..=10000 {
        let mut g = Graphic::new(part.clone());
        g.transform = Matrix::from_translate(i as f32 * 100., 4096.);
        d.set(i, g).unwrap();
    }
    let a = d.sync(&mut s, h, [384, 256], camera).unwrap();
    assert_eq!(a.tiles, 6);
    assert!(a.submissions <= 3);
    s.render().unwrap();
    assert_eq!(s.pixels()[14 * 384 + 14] & 0xffffff, 0xff0000);
    assert_eq!(d.sync(&mut s, h, [384, 256], camera).unwrap().tiles, 0);
    d.replace_part(0, 0, rect(20., 10., 10., 20., 0x0000ff))
        .unwrap();
    assert_eq!(d.sync(&mut s, h, [384, 256], camera).unwrap().tiles, 1);
    let frame = s.render().unwrap();
    assert_eq!(frame.layout_passes, 0);
    assert!(frame.damage.unwrap().edges()[2] <= 128);
    let edited = s.pixels().to_vec();
    assert_eq!(edited[14 * 384 + 24] & 0xffffff, 0x0000ff);
    d.detach(&mut s).unwrap();
    d.sync(&mut s, h, [384, 256], camera).unwrap();
    s.render().unwrap();
    assert_eq!(edited, s.pixels());
    let mut c = camera;
    c.pan([0., -4096.]).unwrap();
    let f = d.sync(&mut s, h, [384, 256], c).unwrap();
    assert_eq!(f.submissions, 3);
    s.render().unwrap();
    assert_eq!(s.pixels()[5 * 384 + 105] & 0xffffff, 0);
    d.remove(1);
    assert_eq!(d.hit([105., 4101.]), None);
    assert!(d.replace_part(0, 99, part).is_err());
    assert_eq!(d.hit([24., 14.]), Some(0));
}
#[test]
fn invalid_replacements_are_atomic() {
    let mut d = art();
    let before = d.export([100., 60., 192., 144.], 1., 0).unwrap();
    let mut g = d.get(1).unwrap().clone();
    g.effects.push(Effect::Blur(f32::NAN));
    assert!(d.set(1, g).is_err());
    assert_eq!(
        d.export([100., 60., 192., 144.], 1., 0).unwrap().pixels(),
        before.pixels()
    );
    assert!(d.export([0., 0., 0., 300.], 1., 0).is_err());
    assert!(d.intersecting([0., 0., f32::NAN, 12.]).is_err());
}
#[test]
fn clipping_at_tile_edges_matches_a_single_render() {
    let mut d = Drawing::new();
    let mut g = Graphic::new(
        Vector::ellipse([178., 21., 130., 155.], Some(Ink::Rgb(0x303030)), None).unwrap(),
    );
    g.clips.push((
        resources::PathBuilder::from_circle(255., 96., 70.).unwrap(),
        FillRule::Winding,
    ));
    g.effects = vec![Effect::Blur(2.), Effect::Shadow([2., 3.], 1., Ink::Rgb(0))];
    d.set(1, g).unwrap();
    let full = d.export([0., 0., 384., 192.], 1., 0).unwrap();
    let crop = d.export([160., 0., 180., 192.], 1., 0).unwrap();
    let mut differences = 0;
    for y in 0..192 {
        for x in 0..180 {
            differences += usize::from(pixel(&full, x + 160, y) != pixel(&crop, x, y));
        }
    }
    assert_eq!(differences, 0);
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU with an explicitly selected adapter"]
fn drawing_skia_gpu() {
    for scale in [1., 1.25, 2.] {
        let (mut s, h) = scene(scale);
        let mut d = art();
        d.sync(&mut s, h, [384, 256], Camera::default()).unwrap();
        s.render().unwrap();
        let sw = s.pixels().to_vec();
        let id = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
        s.set_skia_gpu_adapter(Some(id));
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none());
        assert!(stats.gpu_batches > 0);
        let count = sw
            .iter()
            .zip(s.pixels())
            .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
            .count();
        let peak = [16, 8, 0].map(|k: u32| {
            sw.iter()
                .zip(s.pixels())
                .map(|(a, b)| ((a >> k) as u8).abs_diff((b >> k) as u8))
                .max()
                .unwrap()
        });
        println!(
            "{} {scale}x {count} differing pixels, max RGB {peak:?}",
            stats.gpu_renderer.unwrap()
        );
        assert_eq!(count, 0);
        let mut direct = Scene::new((384. * scale) as u32, (256. * scale) as u32, scale).unwrap();
        let shape = direct
            .append(
                direct.root(),
                Style {
                    size: Size {
                        width: length(64.),
                        height: length(64.),
                    },
                    ..Default::default()
                },
                Visual::Vector(rect(0., 0., 42., 42., 0x123456)),
            )
            .unwrap();
        direct
            .set_matrix(shape, Matrix::from_row(1., 0., 0.5, 1., 12., 12.))
            .unwrap();
        direct.set_skia_gpu_adapter(Some(id));
        let frame = direct.render_skia_gpu().unwrap();
        assert!(frame.gpu_fallback.is_none());
        assert!(frame.gpu_batches > 0);
        let px = |a: f32| (a * scale) as usize;
        assert_eq!(
            direct.pixels()[px(33.) * px(384.) + px(41.)] & 0xffffff,
            0x123456
        );
        assert_eq!(
            direct.pixels()[px(33.) * px(384.) + px(14.)] & 0xffffff,
            0xffffff
        );
    }
}

#[test]
fn index_tracks_replacement_depth_and_removal() {
    let mut d = Drawing::new();
    let mut model = Vec::new();
    for id in 0..400u64 {
        let x = (id * 13 % 230) as f32 - 120.;
        let y = (id * 17 % 121) as f32 - 72.;
        let side = 2f32.powi((id % 8) as i32);
        let mut g = Graphic::new(rect(x, y, side, side, 0));
        g.z = (id % 4) as i32;
        d.set(id, g).unwrap();
        if id % 9 == 0 {
            d.remove(id);
            continue;
        }
        let dx = if id % 5 == 0 {
            d.replace_part(id, 0, rect(x + 300., y, side, side, 0))
                .unwrap();
            300.
        } else {
            0.
        };
        model.push(((id % 4, id), x + dx, y, side));
    }
    model.sort_by_key(|a| a.0);
    for i in -25..70 {
        let x = i as f32 * 6.5;
        let expected: Vec<_> = model
            .iter()
            .filter(|&&(_, l, t, w)| l <= x + 11. && l + w >= x && t <= 16. && t + w >= -5.)
            .map(|m| m.0.1)
            .collect();
        assert_eq!(d.query_bounds([x, -5., 11., 21.]).unwrap(), expected);
    }
}
#[test]
fn view_ownership_and_dpi_change() {
    let mut d = art();
    let (mut s, h) = scene(1.);
    let (mut other, k) = scene(1.);
    d.sync(&mut s, h, [384, 256], Camera::default()).unwrap();
    s.render().unwrap();
    assert!(d.detach(&mut other).is_err());
    assert!(
        d.sync(&mut other, k, [384, 256], Camera::default())
            .is_err()
    );
    s.resize(768, 512, 2.).unwrap();
    assert_eq!(
        d.sync(&mut s, h, [384, 256], Camera::default())
            .unwrap()
            .tiles,
        6
    );
    s.render().unwrap();
    assert_eq!(s.pixels()[200 * 768 + 320] & 0xffffff, 0x004080);
    d.detach(&mut s).unwrap();
    assert_eq!(s.child_order(h).unwrap().count(), 0);
    d.sync(&mut other, k, [384, 256], Camera::default())
        .unwrap();
    other.render().unwrap();
}

#[test]
fn source_replaces_outside_ink_and_removal_restores_every_tile() {
    use drawing::{Paint, PaintSource};
    let (mut s, h) = scene(1.);
    let mut d = Drawing::new();
    let base = Paint::new(PaintSource::Fill(
        box_path(0., 0., 384., 256.),
        FillRule::Winding,
    ));
    d.set_paint(1, base).unwrap();
    d.sync_paths(&mut s, h, [384, 256], Camera::default())
        .unwrap();
    s.render().unwrap();
    let original = s.pixels().to_vec();
    let mut replace = Paint::new(PaintSource::Fill(
        box_path(4., 5., 10., 12.),
        FillRule::Winding,
    ));
    replace.state.composite = BlendMode::Source;
    replace.state.fill = canvas::Brush::Solid([255, 0, 0, 255]);
    d.set_paint(2, replace).unwrap();
    let frame = d
        .sync_paths(&mut s, h, [384, 256], Camera::default())
        .unwrap();
    assert_eq!((frame.frame.tiles, frame.bitmap_tiles), (6, 0));
    s.render().unwrap();
    assert_ne!(s.pixels(), original);
    let export = d.export([0., 0., 384., 256.], 1., 0).unwrap();
    assert_eq!(pixel(&export, 6, 7), [255, 0, 0, 255]);
    assert_eq!(pixel(&export, 300, 211), [0; 4]);
    assert!(d.remove(2));
    assert_eq!(
        d.sync_paths(&mut s, h, [384, 256], Camera::default())
            .unwrap()
            .frame
            .tiles,
        6
    );
    s.render().unwrap();
    assert!(s.pixels() == original);
}

#[test]
fn rgba_patch_and_gradient_preserve_alpha_across_tile_boundaries() {
    use drawing::{Paint, PaintSource};
    let mut d = Drawing::new();
    let mut gradient = canvas::Gradient::linear([0., 0.], [320., 0.]);
    gradient.add_stop(0., [12, 24, 36, 255]).unwrap();
    gradient.add_stop(1., [97, 116, 131, 255]).unwrap();
    let mut paint = Paint::new(PaintSource::Fill(
        box_path(0., 0., 320., 16.),
        FillRule::Winding,
    ));
    paint.state.fill = canvas::Brush::Gradient(gradient);
    d.set_paint(1, paint.clone()).unwrap();
    let bytes = [0, 0, 0, 0, 255, 0, 0, 128];
    d.set_paint(2, Paint::pixels([255, 4], [2, 1], &bytes).unwrap())
        .unwrap();
    let mut c = Canvas2D::new(320, 16).unwrap();
    c.state = paint.state;
    c.fill_rect([0., 0., 320., 16.]);
    c.put_image_data([255, 4], [2, 1], &bytes).unwrap();
    let out = d.export([0., 0., 320., 16.], 1., 0).unwrap();
    assert_eq!(pixel(&out, 255, 4), [0; 4]);
    assert_eq!(pixel(&out, 256, 4), [128, 0, 0, 128]);
    let mut expected = c.get_image_data([0, 0], [320, 16]).unwrap();
    for [r, g, b, a] in expected.as_chunks_mut::<4>().0 {
        for channel in [r, g, b] {
            *channel = ((u16::from(*channel) * u16::from(*a) + 127) / 255) as u8;
        }
    }
    assert!(out.pixels() == expected);
    let (mut s, h) = scene(1.);
    let frame = d
        .sync_paths(&mut s, h, [384, 256], Camera::default())
        .unwrap();
    assert_eq!(frame.bitmap_tiles, 0);
    s.render().unwrap();
    let replay = s.pixels().to_vec();
    d.sync(&mut s, h, [384, 256], Camera::default()).unwrap();
    s.render().unwrap();
    assert!(s.pixels() == replay);
}
