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
fn byte_lookup_and_edits_distinguish_scalar_and_grapheme_boundaries_before_layout() {
    for cluster in ["a\u{301}", "👩\u{200d}🚀", "🇨🇳", "👍🏽"] {
        let mut d = Document::new(cluster);
        let end = Position(0, cluster.len());
        for (byte, _) in cluster.char_indices().skip(1) {
            let pos = Position(0, byte);
            assert_eq!(d.position_at_byte(byte), Some(pos));
            assert_eq!(d.byte_offset(pos), Some(byte));
            assert!(d.replace(pos..pos, "!", Format::default()).is_err());
            assert!(d.format(pos..end, Format::default()).is_err());
            assert_eq!(d.text(0), Some(cluster));
        }
        assert!(d.shaped(0).is_none());
        d.replace(Position(0, 0)..end, "x", Format::default())
            .unwrap();
        assert_eq!(d.text(0), Some("x"));
    }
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
    let c = Cursor::from_byte_index(d.shaped(0).unwrap(), 6, Affinity::Downstream);
    assert!(d.step(0, c, true).unwrap().index() < 6);
    assert!(d.step(0, c, false).unwrap().index() > 6);
}
#[test]
fn polygon_algebra_and_offsets() {
    let a = square(0.);
    let b = square(5.);
    for (op, bits) in [
        (OverlayRule::Subject, [true, true, false]),
        (OverlayRule::Clip, [false, true, true]),
        (OverlayRule::InverseDifference, [false, false, true]),
        (OverlayRule::Union, [true, true, true]),
        (OverlayRule::Difference, [true, false, false]),
        (OverlayRule::Xor, [true, false, true]),
        (OverlayRule::Intersect, [false, true, false]),
    ] {
        let v = paint(&a.combine(&b, op).unwrap());
        assert_eq!([2., 7., 12.].map(|x| v.contains([x, 5.])), bits)
    }
    assert!(paint(&a.offset(2.).unwrap()).contains([-1., 5.]));
    assert!(!paint(&a.offset(-2.).unwrap()).contains([1., 5.]));
    assert!(a.combine(&a, OverlayRule::Xor).unwrap().path().is_none());
}

#[test]
fn region_normalizes_crossings_duplicates_and_holes_for_both_fills() {
    let bow = Region::new(vec![vec![[0., 0.], [8., 8.], [0., 8.], [8., 0.]]]).unwrap();
    let v = paint(&bow);
    assert!(v.contains([4., 1.]) && v.contains([4., 7.]));
    assert!(!v.contains([1., 4.]));
    let shell = vec![[0., 0.], [20., 0.], [20., 20.], [0., 20.], [0., 0.]];
    let hole = vec![[5., 5.], [15., 5.], [15., 15.], [5., 15.]];
    let ring = Region::new(vec![shell.clone(), hole]).unwrap();
    let empty = Region::new(vec![shell.clone(), shell]).unwrap();
    assert!(empty.contours().is_empty());
    assert!(paint(&ring.offset(6.).unwrap()).contains([10., 10.]));
    assert!(ring.offset(-8.).unwrap().path().is_none());
    for (distance, expected) in [
        (0., [true, true, false, false]),
        (2., [true, true, true, false]),
        (-2., [false, true, false, false]),
    ] {
        let offset = ring.offset(distance).unwrap();
        for rule in [FillRule::Winding, FillRule::EvenOdd] {
            let v = Vector::path(offset.path().unwrap(), Some((Ink::Rgb(0), rule)), None).unwrap();
            assert_eq!([1., 2.5, 6., 10.].map(|x| v.contains([x, 10.])), expected);
        }
    }
}

#[test]
fn bevel_offsets_merge_neighbours_and_erase_collapsed_interiors() {
    let a = square(0.);
    let b = square(12.);
    let joined = a.combine(&b, OverlayRule::Union).unwrap();
    let wider = paint(&joined.offset(2.).unwrap());
    assert!(wider.contains([11., 5.]));
    assert!(wider.contains([-0.5, -0.5]));
    assert!(!wider.contains([-1.5, -1.5]));
    for distance in [-5., -8.] {
        assert!(a.offset(distance).unwrap().path().is_none());
    }
    assert!(a.offset(f32::NAN).is_err());
    assert!(a.offset(f32::INFINITY).is_err());
    assert_eq!(a.offset(0.).unwrap().contours(), a.contours());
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
    let image = Image::svg(out.svg().unwrap().as_bytes()).unwrap();
    let mut canvas = ruvis::ui::canvas::Canvas2D::new(96, 96).unwrap();
    canvas.draw_image_at(&image, [0., 0.]).unwrap();
    let actual = canvas.get_image_data([0, 0], [96, 96]).unwrap();
    assert!(actual.chunks_exact(4).any(|p| p == [255, 0, 0, 255]));
    assert!(actual.chunks_exact(4).any(|p| p == [0; 4]));
    assert!(
        actual
            .chunks_exact(4)
            .zip(out.pixels().chunks_exact(4))
            .all(|(a, b)| a[3] == b[3])
    );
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
fn paper_preserves_fractional_points_pixel_dimensions_and_opacity() {
    let mut d = GroupDrawing::default();
    d.sync(&grouped()).unwrap();
    let out = d.drawing().export([0., 0., 13., 7.], 1., 0).unwrap();
    for dpi in [0., 0.99, 9601., f32::INFINITY, f32::NAN] {
        assert!(matches!(out.pdf(dpi), Err(Error::Invalid)));
    }
    for dpi in [1., 72., 96., 300., 432., 9600.] {
        let pdf = out.pdf(dpi).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let media_box = text
            .split_once("/MediaBox")
            .unwrap()
            .1
            .split_once('[')
            .unwrap()
            .1
            .split_once(']')
            .unwrap()
            .0;
        let values: Vec<f32> = media_box
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let points_per_pixel = 72. / dpi;
        assert_eq!(
            values,
            [0., 0., 13. * points_per_pixel, 7. * points_per_pixel],
            "{text}"
        );
        assert!(text.contains("/Width 13") && text.contains("/Height 7"));
        assert!(text.contains("/DeviceRGB"));
        assert!(!text.contains("/SMask") && !text.contains("/DCTDecode"));
    }
}
#[test]
fn svg_snapshot_keeps_translucency_even_after_printing() {
    let mut part = Graphic::new(paint(&square(0.)));
    part.opacity = 0.5;
    let mut group = Group::default();
    group.insert(1, part);
    let mut d = GroupDrawing::default();
    d.sync(&group).unwrap();
    let out = d.drawing().export([0., 0., 12., 7.], 1., 0).unwrap();
    let alpha = out.pixels()[3];
    assert!((1..255).contains(&alpha));
    out.pdf(72.).unwrap();
    let source = out.svg().unwrap();
    assert!(source.contains("data:image/png;base64,"));
    let image = Image::svg(source.as_bytes()).unwrap();
    assert_eq!(image.intrinsic_size(), [12., 7.]);
    let mut canvas = ruvis::ui::canvas::Canvas2D::new(12, 7).unwrap();
    canvas.draw_image_at(&image, [0., 0.]).unwrap();
    assert_eq!(
        canvas.get_image_data([5, 4], [1, 1]).unwrap(),
        [255, 0, 0, alpha]
    );
    assert_eq!(canvas.get_image_data([11, 4], [1, 1]).unwrap(), [0; 4]);
}
#[test]
fn vector_output_keeps_an_editable_inner_hole() {
    let ring = Region::new(vec![
        vec![[0., 0.], [20., 0.], [20., 20.], [0., 20.]],
        vec![[5., 5.], [15., 5.], [15., 15.], [5., 15.]],
    ])
    .unwrap();
    assert!(ring.svg([20, 0], 0).is_err());
    let source = ring.svg([20, 20], 0x123456).unwrap();
    let xml = roxmltree::Document::parse(&source).unwrap();
    let path = xml.descendants().find(|n| n.has_tag_name("path")).unwrap();
    assert_eq!(path.attribute("fill-rule"), Some("evenodd"));
    assert!(!xml.descendants().any(|n| n.has_tag_name("image")));
    let image = Image::svg(source.as_bytes()).unwrap();
    let mut canvas = ruvis::ui::canvas::Canvas2D::new(20, 20).unwrap();
    canvas.draw_image_at(&image, [0., 0.]).unwrap();
    assert_eq!(
        canvas.get_image_data([2, 2], [1, 1]).unwrap(),
        [0x12, 0x34, 0x56, 255]
    );
    assert_eq!(canvas.get_image_data([10, 10], [1, 1]).unwrap(), [0; 4]);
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
fn icc_keeps_independent_channel_curves_and_validates_samples_first() {
    let srgb = ColorProfile::new_srgb();
    let mut custom = ColorProfile::new_srgb();
    custom.cicp = None;
    custom.red_trc = ColorProfile::new_aces_cg_linear().red_trc;
    let source = ColorProfile::new_from_slice(&custom.encode().unwrap()).unwrap();
    assert_ne!(source.red_trc, source.green_trc);
    let mut samples = [[0.5; 3]];
    convert_rgb(&source, &srgb, &mut samples).unwrap();
    let [red, green, blue] = samples[0];
    assert!(red > green && red > blue);

    let mut invalid = [[0.5; 3], [0., f32::INFINITY, 0.]];
    let original = invalid;
    assert!(matches!(
        convert_rgb(&source, &srgb, &mut invalid),
        Err(Error::Invalid)
    ));
    assert_eq!(invalid, original);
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
    let ring = square(0.).combine(&hole, OverlayRule::Difference).unwrap();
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

#[test]
fn document_handles_utf16_hit_tests_and_visual_selection() {
    let text = "A\u{301}😃B";
    let mut d = Document::new(text);
    d.layout(0..1, 400.).unwrap();
    let layout = d.shaped(0).unwrap();
    assert!(layout.selection(1..3).is_none());
    assert!(layout.selection(3..6).is_none());
    let b = layout.selection(7..8).unwrap();
    let b = b.first().unwrap().rect;
    assert!(b.width() > 0.);
    let y = (b.top + b.bottom) / 2.;
    let left = Cursor::from_point(layout, b.left + 0.1 * b.width(), y);
    let right = Cursor::from_point(layout, b.right - 0.1 * b.width(), y);
    assert_eq!([left.index(), right.index()], [7, 8]);
    assert_eq!(left.previous_visual(layout).index(), 3);
    assert_eq!(right.next_visual(layout).index(), text.len());
    assert_eq!(
        Cursor::from_byte_index(layout, 5, Affinity::Downstream).index(),
        3
    );
}

#[test]
fn document_inline_geometry_and_glyph_brush_share_one_layout() {
    let mut d = Document::new("AB");
    let at = d.object(Position(0, 1), 87, [20., 18.]).unwrap();
    d.format(
        at..Position(0, 5),
        Format {
            color: 0x421763ff,
            ..Default::default()
        },
    )
    .unwrap();
    d.layout(0..1, 200.).unwrap();
    let layout = d.shaped(0).unwrap();
    let object = layout.inline_boxes().next().unwrap();
    let expected = layout.paragraph().get_rects_for_placeholders()[0].rect;
    assert_eq!([object.x, object.y], [expected.left, expected.top]);
    let mut brushes = Vec::new();
    d.fragments(0, |item| {
        if let Fragment::Glyph(_, Ink::Rgba(brush)) = item {
            brushes.push(brush)
        }
    })
    .unwrap();
    assert_eq!(brushes, [255, 0x421763ff]);
}

#[test]
fn document_wrap_policy_keeps_source_and_inline_positions() {
    use ruvis::ui::{ParagraphStyle, WordBreak};
    let text = "abcdefghijklmnop";
    let mut d = Document::new(text);
    let normal = ParagraphStyle::default();
    d.style_paragraphs(0..1, normal).unwrap();
    d.layout(0..1, 40.).unwrap();
    assert_eq!(d.shaped(0).unwrap().lines().count(), 1);
    let wrap = ParagraphStyle {
        word_break: WordBreak::BreakAll,
        ..normal
    };
    d.style_paragraphs(0..1, wrap).unwrap();
    d.object(Position(0, 8), 300, [10., 12.]).unwrap();
    d.layout(0..1, 40.).unwrap();
    let layout = d.shaped(0).unwrap();
    assert!(layout.lines().count() > 1);
    assert_eq!(d.text(0), Some("abcdefgh\u{fffc}ijklmnop"));
    let embedded = layout.inline_boxes().next().unwrap();
    assert_eq!((embedded.id, embedded.index), (300, 8));
    let hit = Cursor::from_point(layout, embedded.x + 1., embedded.y + 1.);
    assert_eq!(hit.index(), 8);
    assert!(
        layout
            .selection(8..11)
            .unwrap()
            .iter()
            .any(|b| b.rect.width() == 10.)
    );
    assert!(
        layout
            .glyph_runs()
            .iter()
            .flat_map(|r| &r.glyphs)
            .all(|g| g.index < text.len() + 3)
    );
}

#[test]
fn document_soft_wrap_preserves_both_visual_caret_sites() {
    let mut d = Document::new("abcdefghijklmnop");
    d.layout(0..1, 40.).unwrap();
    let layout = d.shaped(0).unwrap();
    let index = layout
        .glyph_runs()
        .iter()
        .find(|r| r.line == 1)
        .unwrap()
        .glyphs[0]
        .index;
    assert!(index > 0);
    let end = Cursor::from_byte_index(layout, index, Affinity::Upstream);
    let start = Cursor::from_byte_index(layout, index, Affinity::Downstream);
    assert_eq!(d.step(0, end, true), Some(start));
    assert_eq!(d.step(0, start, false), Some(end));
    assert!(end.previous_visual(layout).index() < index);
    assert!(start.next_visual(layout).index() > index);
}

#[test]
fn document_style_boundary_can_fall_inside_an_inserted_grapheme() {
    let mut d = Document::new("ax");
    let at = Position(0, 1);
    d.replace(
        at..at,
        "\u{301}",
        Format {
            color: 0xaa2233ff,
            ..Default::default()
        },
    )
    .unwrap();
    d.layout(0..1, 240.).unwrap();
    let layout = d.shaped(0).unwrap();
    assert_eq!(layout.styles()[1].range, 1..3);
    assert!(layout.selection(1..3).is_none());
    let start = Cursor::from_byte_index(layout, 0, Affinity::Downstream);
    assert_eq!(start.next_visual(layout).index(), 3);
}
