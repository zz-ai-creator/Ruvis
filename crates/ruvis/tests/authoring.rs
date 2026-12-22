#![cfg(feature = "authoring")]
use ruvis::ui::{Error, Graphic, Image, Ink, Matrix, Vector, authoring::*, resources::FillRule};
fn square(x: f32) -> Region {
    Region::new(vec![vec![[x, 0.], [x + 10., 0.], [x + 10., 10.], [x, 10.]]]).unwrap()
}
fn paint(r: &Region) -> Vector {
    Vector::path(
        r.path().unwrap(),
        Some((Ink::Rgb(0xff0000), FillRule::EvenOdd)),
        None,
    )
    .unwrap()
}
#[test]
fn selection_spans_objects_and_paragraphs() {
    let mut d = Document::new("a\u{301}bc\nsecond");
    assert!(
        d.replace(Position(0, 1)..Position(0, 3), "bad", Format::default())
            .is_err()
    );
    let caret = d
        .replace(Position(0, 3)..Position(1, 3), "b\nc", Format::default())
        .unwrap();
    assert_eq!(caret, Position(1, 1));
    assert_eq!(d.text(1), Some("cond"));
    d.object(caret, 71, [40., 20.]).unwrap();
    d.format(
        Position(0, 3)..Position(1, 5),
        Format {
            size: 23.,
            weight: 700,
            features: "'liga' 0".into(),
            axes: "'wght' 650".into(),
            color: 0x123456ff,
        },
    )
    .unwrap();
    assert_eq!(d.layout(0..2, 240.).unwrap(), 2);
    assert_eq!(d.shaped(1).unwrap().inline_boxes().next().unwrap().id, 71);
    assert!(
        d.shaped(0)
            .unwrap()
            .styles()
            .iter()
            .any(|s| s.brush == 0x123456ff)
    );
}
#[test]
fn visible_only_reflow() {
    let mut d = Document::new(&"a\n".repeat(100000));
    assert_eq!(d.layout(90000..90010, 100.).unwrap(), 10);
    assert_eq!(d.layout(90001..90011, 100.).unwrap(), 1);
    assert!(d.shaped(90000).is_none());
    let at = Position(90004, 1);
    d.replace(at..at, " changed", Format::default()).unwrap();
    assert_eq!(d.layout(90001..90011, 100.).unwrap(), 1);
    d.replace(at..at, "\n", Format::default()).unwrap();
    assert_eq!(d.layout(90001..90011, 100.).unwrap(), 2);
    assert_eq!(d.layout(90001..90011, 80.).unwrap(), 10);
}
#[test]
fn visual_order_reverses_inside_rtl_run() {
    let mut d = Document::new("abc \u{05d0}\u{05d1}\u{05d2} xyz");
    d.layout(0..1, 400.).unwrap();
    let c = parley::Cursor::from_byte_index(d.shaped(0).unwrap(), 6, parley::Affinity::Downstream);
    assert!(d.step(0, c, true).unwrap().index() < 6);
    assert!(d.step(0, c, false).unwrap().index() > 6);
}
#[test]
fn polygon_algebra_and_offsets() {
    let a = square(0.);
    let b = square(5.);
    for (op, bits) in [
        (OverlayRule::Union, [true, true, true]),
        (OverlayRule::Difference, [true, false, false]),
        (OverlayRule::Xor, [true, false, true]),
        (OverlayRule::Intersect, [false, true, false]),
    ] {
        let v = paint(&a.combine(&b, op));
        assert_eq!([2., 7., 12.].map(|x| v.contains([x, 5.])), bits)
    }
    assert!(paint(&a.offset(2.).unwrap()).contains([-1., 5.]));
    assert!(!paint(&a.offset(-2.).unwrap()).contains([1., 5.]));
    assert!(a.combine(&a, OverlayRule::Xor).path().is_none());
}
#[test]
fn pen_pressure_tilt_and_smoothing() {
    let s = |x, p, t| PenSample {
        point: [x, 0.],
        pressure: p,
        tilt: [t, 0.],
    };
    let samples = [s(0., 0.2, 0.), s(20., 1., 90.)];
    let path = pen_path(&samples, 8., 0.5).unwrap();
    assert_eq!(path.bounds().right(), 16.);
    let v = Vector::path(path, Some((Ink::Rgb(0), FillRule::Winding)), None).unwrap();
    assert!(v.contains([10., 5.]));
    assert!(!v.contains([0., 3.]));
    assert!(v.contains([9., 0.]));
    assert!(pen_path(&[s(0., 2., 0.)], 1., 0.).is_err());
}
fn grouped() -> Group {
    let mut g = Group::default();
    g.insert(1, Graphic::new(paint(&square(0.))));
    let mut root = Group::default();
    root.include(
        g.placed(
            Matrix::from_translate(2., 0.),
            &[(square(3.).path().unwrap(), FillRule::EvenOdd)],
        )
        .unwrap(),
    )
    .unwrap();
    root.placed(
        Matrix::from_scale(2., 2.),
        &[(square(0.).path().unwrap(), FillRule::EvenOdd)],
    )
    .unwrap()
}
#[test]
fn nested_clip_and_cache() {
    let mut d = GroupDrawing::default();
    let g = grouped();
    assert_eq!(d.sync(&g).unwrap(), 1);
    assert_eq!(d.sync(&g).unwrap(), 0);
    let image = d.drawing().export([0., 0., 32., 32.], 1., 0).unwrap();
    assert_eq!(
        [8, 11, 19, 21].map(|x| image.pixels()[(32 * 4 + x) * 4 + 3]),
        [0, 255, 255, 0]
    );
    assert_eq!(d.sync(&Group::default()).unwrap(), 1);
    assert!(d.drawing().get(1).is_none());
}
#[test]
fn tile_window_and_budget() {
    let mut p = Pyramid::new([100001, 40000], 64, 64 * 64 * 8).unwrap();
    let mut calls = 0;
    let mut load = |Tile(_, [_, _, w, h])| {
        calls += 1;
        Image::from_rgba8(w, h, &vec![255; (w * h * 4) as usize])
    };
    let a = p.visible([0, 0, 256, 128], 0.5, &mut load).unwrap();
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].0.0, 1);
    p.visible([128, 0, 256, 128], 0.5, &mut load).unwrap();
    let edge = p.visible([100000, 0, 10, 10], 1., &mut load).unwrap();
    assert_eq!(edge[0].0.1[2], 33);
    assert_eq!(calls, 4);
    assert!(p.bytes() <= 64 * 64 * 8)
}
#[test]
fn paper_and_vector_output() {
    struct Printer(bool);
    impl PrintTarget for Printer {
        fn submit(&mut self, page: [f32; 2], pdf: &[u8]) -> Result<(), Error> {
            assert_eq!(page, [16., 16.]);
            assert!(pdf.starts_with(b"%PDF-1.4"));
            assert!(pdf.ends_with(b"%%EOF\n"));
            let text = String::from_utf8_lossy(pdf);
            let x = text
                .split("startxref\n")
                .nth(1)
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap();
            assert!(pdf[x..].starts_with(b"xref\n"));
            self.0 = true;
            Ok(())
        }
    }
    let mut d = GroupDrawing::default();
    d.sync(&grouped()).unwrap();
    let out = d.drawing().export([0., 0., 32., 32.], 3., 0).unwrap();
    assert_eq!(out.size(), [96, 96]);
    let mut p = Printer(false);
    out.print(432., &mut p).unwrap();
    assert!(p.0);
    for s in [
        out.svg().unwrap(),
        square(0.).svg([96, 96], 0xff0000).unwrap(),
    ] {
        assert_eq!(
            Image::decode(s.as_bytes()).unwrap().intrinsic_size(),
            [96., 96.]
        );
    }
}
#[test]
fn icc_roundtrip_and_linear_blend() {
    let s = ColorProfile::new_srgb();
    let p =
        ColorProfile::new_from_slice(&ColorProfile::new_display_p3().encode().unwrap()).unwrap();
    let mut c = [[0.8, 0.2, 0.1]];
    let original = c;
    convert_rgb(&s, &p, &mut c).unwrap();
    assert_ne!(c, original);
    convert_rgb(&p, &s, &mut c).unwrap();
    for (x, y) in c[0].iter().zip(original[0]) {
        assert!((x - y).abs() < 0.001);
    }
    assert_eq!(
        Linear([2., 0., 0., 0.5]).over(Linear([0., 0., 1., 1.])),
        Linear([1., 0., 0.5, 1.])
    );
}

#[test]
fn outlines_and_inline_boxes_follow_visual_order() {
    let mut d = Document::new("ab");
    d.object(Position(0, 1), 20, [8., 12.]).unwrap();
    d.layout(0..1, 200.).unwrap();
    let mut order = Vec::new();
    d.fragments(0, |item| match item {
        Fragment::Object(b) => order.push(b.id),
        Fragment::Glyph(p, ink) => {
            let v = Vector::path(p, Some((ink, FillRule::Winding)), None).unwrap();
            let _g = Graphic::new(v);
            order.push(0)
        }
    })
    .unwrap();
    assert_eq!(order, [0, 20, 0]);
}

#[test]
fn curves_holes_and_degenerate_inputs() {
    let circle = ruvis::ui::resources::PathBuilder::from_circle(5., 5., 3.).unwrap();
    let hole = Region::from_path(&circle).unwrap();
    let ring = square(0.).combine(&hole, OverlayRule::Difference);
    let v = paint(&ring);
    assert!(!v.contains([5., 5.]));
    assert!(v.contains([1., 5.]));
    let larger = paint(&ring.offset(1.).unwrap());
    assert!(!larger.contains([5., 5.]));
    assert!(larger.contains([2.5, 5.]));
    assert!(Region::new(Vec::new()).unwrap().path().is_none());
    assert!(Region::new(vec![vec![[f32::NAN, 0.]; 3]]).is_err());
}

#[test]
fn bounded_document_repaint() {
    let mut d = Document::new(&"abc\n".repeat(100000));
    assert_eq!(
        d.layout_window(100..110, 120., 2).unwrap(),
        (98..112).collect::<Vec<_>>()
    );
    assert_eq!(d.cached_text(), (14, 42));
    assert_eq!(d.layout_window(101..111, 120., 2).unwrap(), [112]);
    let at = Position(104, 1);
    d.replace(at..at, "xyz", Format::default()).unwrap();
    assert_eq!(d.layout_window(101..111, 120., 2).unwrap(), [104]);
    assert_eq!(d.cached_text(), (14, 45));
    assert!(d.layout_window(101..111, 120., 2).unwrap().is_empty());
    d.layout_window(0..0, 120., 2).unwrap();
    assert_eq!(d.cached_text(), (0, 0));
}

#[test]
fn indexed_history_preserves_boundaries_and_objects() {
    let mut d = Document::new(&"abcdef\n".repeat(130));
    d.set_history_limit(3);
    let end = Position(130, 0);
    assert_eq!(d.byte_offset(end), Some(910));
    let at = Position(64, 1);
    d.object(at, 45, [10., 12.]).unwrap();
    assert_eq!(d.position_at_byte(450), None);
    assert_eq!(d.position_at_byte(913), Some(end));
    d.replace(at..Position(64, 4), "x\ny", Format::default())
        .unwrap();
    assert_eq!(d.position_at_byte(913), Some(Position(131, 0)));
    assert!(d.undo());
    assert!(d.text(64).unwrap().contains('\u{fffc}'));
    assert!(d.undo());
    assert_eq!(d.position_at_byte(910), Some(end));
    assert!(d.redo());
    assert_eq!(d.byte_offset(end), Some(913));
    assert_eq!(d.position_at_byte(914), None);
}

#[test]
#[ignore = "release document latency probe"]
fn hundred_thousand_rows() {
    let text = "0123456789\n".repeat(100_000);
    let mut d = Document::new(text.trim_end());
    let mut at = Position(50000, 0);
    let mut lat = Vec::new();
    assert_eq!(d.layout(49980..50020, 640.).unwrap(), 40);
    for i in 0..1000 {
        let t = std::time::Instant::now();
        at = d.replace(at..at, "a", Format::default()).unwrap();
        assert_eq!(at, Position(50000, i + 1));
        assert_eq!(d.layout(49980..50020, 640.).unwrap(), 1);
        lat.push(t.elapsed().as_nanos());
    }
    lat.sort();
    println!(
        "edit+layout ns p50 {} p90 {} p99 {}",
        lat[499], lat[899], lat[989]
    );
}
