#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

fn label(text: &str) -> (Scene, Handle) {
    let mut s = Scene::new(300, 80, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(260.),
                    height: length(60.),
                },
                ..Default::default()
            },
            Visual::Text(text.into(), 16., 400, Ink::Rgb(0)),
        )
        .unwrap();
    (s, h)
}

#[test]
fn tab_stops_use_line_origin_and_preserve_other_shaping() {
    let (mut s, h) = label("A\tB");
    let orig = s.text_metrics(h, None).unwrap().width;
    s.set_tab_size(h, Some(TabSize::Length(40.))).unwrap();
    let w = s.text_metrics(h, None).unwrap().width;
    s.set_tab_size(h, Some(TabSize::Length(80.))).unwrap();
    assert!((s.text_metrics(h, None).unwrap().width - w - 40.).abs() < 0.001);
    s.set_tab_size(h, Some(TabSize::Spaces(2.))).unwrap();
    let narrow = s.text_metrics(h, None).unwrap().width;
    s.set_tab_size(h, Some(TabSize::Spaces(8.))).unwrap();
    assert!(s.text_metrics(h, None).unwrap().width > narrow);
    assert!(s.set_tab_size(h, Some(TabSize::Length(-1.))).is_err());
    s.set_tab_size(h, None).unwrap();
    assert_eq!(s.text_metrics(h, None).unwrap().width, orig);
}

#[test]
fn underline_and_shadow_restore() {
    let (mut s, h) = label("Test");
    s.set_text_runs(
        h,
        vec![TextRun {
            text: "Test".into(),
            ink: Ink::Rgb(0),
            size: 16.,
            weight: 400,
            italic: false,
            underline: true,
        }],
    )
    .unwrap();
    s.render().unwrap();
    let pixels = s.pixels().to_vec();
    s.set_underline_offset(h, Some(8.)).unwrap();
    s.render().unwrap();
    assert_ne!(s.pixels(), pixels);
    s.set_underline_offset(h, None).unwrap();
    let red = Shadow {
        x: 60.,
        y: 0.,
        blur: 0.,
        spread: 0.,
        color: Ink::Rgb(0xff0000),
    };
    let blue = Shadow {
        color: Ink::Rgb(0x0000ff),
        blur: 3.,
        ..red
    };
    s.set_text_shadows(h, &[red, blue]).unwrap();
    s.render().unwrap();
    assert!(
        s.pixels()
            .chunks(300)
            .any(|row| row[60..130].contains(&0xff0000))
    );
    assert!(
        s.set_text_shadows(h, &[Shadow { spread: 1., ..red }])
            .is_err()
    );
    s.set_text_shadows(h, &[]).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), pixels);
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU"]
fn shadow_atlas_skia_gpu() {
    let (mut s, h) = label("Coverage");
    let mut renderer = SkiaGpuRenderer::new(
        std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|v| v.parse().unwrap()),
    )
    .unwrap();
    s.set_gpu_effects(true);
    let red = Shadow {
        x: 100.5,
        color: Ink::Rgb(0xff0000),
        ..Default::default()
    };
    let blue = Shadow {
        x: 110.,
        blur: 4.,
        color: Ink::Rgb(255),
        ..Default::default()
    };
    s.set_text_shadows(h, &[red, blue]).unwrap();
    let st = renderer.render(&mut s, true).unwrap();
    assert!(st.gpu_renderer.is_some() && st.gpu_fallback.is_none());
    assert_eq!((st.gpu_upload_bytes, st.gpu_atlas_bytes), (0, 0));
    assert_eq!(st.gpu_readback_bytes, s.pixels().len() * 4);
    let pixels = s.pixels().to_vec();
    assert!(
        pixels
            .chunks(300)
            .any(|row| row[100..200].contains(&0xff0000))
    );
    s.set_opacity(h, 0.5).unwrap();
    let st = renderer.render(&mut s, true).unwrap();
    assert_eq!(st.gpu_upload_bytes, 0);
    assert_ne!(s.pixels(), pixels);
    s.set_opacity(h, 1.).unwrap();
    renderer.render(&mut s, true).unwrap();
    assert_eq!(s.pixels(), pixels);
    s.set_text_shadows(h, &[]).unwrap();
    renderer.render(&mut s, true).unwrap();
    assert!(
        s.pixels()
            .chunks(300)
            .all(|row| row[100..200].iter().all(|&p| p == 0xffffff))
    );
}
