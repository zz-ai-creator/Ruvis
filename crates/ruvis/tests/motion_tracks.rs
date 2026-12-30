#![cfg(all(feature = "ui", not(target_arch = "wasm32")))]
use MotionProperty as P;
use MotionValue as V;
use ruvis::ui::{taffy::prelude::*, *};
use std::time::{Duration, Instant};
fn fixture() -> (Scene, Handle, Instant) {
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(40.),
                    height: length(20.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xff0000), 0.),
        )
        .unwrap();
    s.control(h, "Move", Role::Button).unwrap();
    let start = Instant::now();
    s.set_clock_time(Some(start));
    (s, h, start)
}
fn timing(ms: u64) -> MotionTiming {
    MotionTiming {
        duration: Duration::from_millis(ms),
        ..Default::default()
    }
}
fn key(offset: f64, value: V) -> MotionKey {
    MotionKey {
        offset,
        value,
        easing: Easing::Linear,
    }
}
fn track(property: P, a: V, b: V) -> MotionTrack {
    MotionTrack {
        property,
        frames: vec![key(0., a), key(1., b)],
    }
}
fn fade() -> MotionTrack {
    track(P::Opacity, V::Scalar(0.), V::Scalar(1.))
}
fn x(n: f32) -> V {
    V::Position([MotionLength::px(n), MotionLength::default()])
}
fn at(s: &mut Scene, t: Instant, ms: u64) {
    s.tick(t + Duration::from_millis(ms));
    s.render().unwrap();
}
#[test]
fn finish_only_seeks_the_selected_finite_timeline() {
    let (mut s, h, t) = fixture();
    let id = s
        .play_motion(
            h,
            &[fade()],
            MotionTiming {
                iterations: 1.5,
                delay_ns: 20_000_000,
                ..timing(100)
            },
        )
        .unwrap();
    let other = s
        .play_motion(
            h,
            &[track(P::Rotate, V::Scalar(0.), V::Scalar(1.))],
            MotionTiming {
                iterations: f64::INFINITY,
                ..timing(100)
            },
        )
        .unwrap();
    at(&mut s, t, 30);
    s.pause_motion(id, true).unwrap();
    let before = s.sample_motion(other).unwrap();
    assert_eq!(s.finish_motion(other), Err(Error::Invalid));
    s.finish_motion(id).unwrap();
    let end = s.presented_motion(id).unwrap();
    assert_eq!(end.phase, MotionPhase::After);
    assert_eq!(end.elapsed, Duration::from_millis(170));
    assert_eq!(end.tracks[0].value, V::Scalar(0.5));
    assert_eq!(s.sample_motion(other).unwrap().elapsed, before.elapsed);
    assert_eq!(
        s.sample_motion(other).unwrap().tracks[0].value,
        before.tracks[0].value
    );
    at(&mut s, t, 80);
    assert_eq!(s.sample_motion(id).unwrap().elapsed, end.elapsed);
    assert_eq!(
        s.sample_motion(id).unwrap().tracks[0].value,
        end.tracks[0].value
    );
    assert!(s.cancel_motion(id, MotionCancel::Restore));
    assert_eq!(s.finish_motion(id), Err(Error::Stale));
}

#[test]
fn rotation_pulse_and_nanosecond_boundaries() {
    let (mut s, h, t) = fixture();
    let mut pulse = fade();
    pulse.frames.insert(1, key(0.3, V::Scalar(1.)));
    pulse.frames[2].value = V::Scalar(0.);
    let id = s
        .play_motion(
            h,
            &[
                track(P::Rotate, V::Scalar(0.), V::Scalar(std::f32::consts::TAU)),
                pulse,
            ],
            timing(1000),
        )
        .unwrap();
    for (ms, value) in [
        (150, 0.5),
        (250, 0.8333333),
        (300, 1.),
        (650, 0.5),
        (1000, 0.),
    ] {
        at(&mut s, t, ms);
        let a = s.sample_motion(id).unwrap();
        if ms == 250 {
            assert_eq!(a.tracks[0].value, V::Scalar(std::f32::consts::FRAC_PI_2));
            assert_eq!(s.hit_test(20, 25), Some(h));
        }
        if ms == 1000 {
            assert_eq!(a.tracks[0].value, V::Scalar(std::f32::consts::TAU));
            assert_eq!(a.phase, MotionPhase::After)
        }
        let V::Scalar(actual) = a.tracks[1].value else {
            panic!()
        };
        assert!((actual - value).abs() < 1e-6);
    }
    assert!(s.deadline().is_none());
    let id = s
        .play_motion(
            h,
            &[MotionTrack {
                property: P::Opacity,
                frames: vec![
                    key(0., V::Scalar(0.)),
                    key(0.3, V::Scalar(1.)),
                    key(1., V::Scalar(0.)),
                ],
            }],
            timing(1000),
        )
        .unwrap();
    for ns in [
        299999999, 300000000, 300000001, 999999999, 1000000000, 1000000001,
    ] {
        s.set_clock_time(Some(t + Duration::from_nanos(1000000000 + ns)));
        let a = s.sample_motion(id).unwrap();
        let k = &a.tracks[0];
        assert_eq!(k.segment, usize::from(ns >= 300000000));
        assert_eq!(k.linear == 0., ns == 300000000);
        assert_eq!(k.linear == 1., ns >= 1000000000);
    }
}
#[test]
fn interruption_partial_replacement_and_atomic_failure() {
    let (mut s, h, t) = fixture();
    let id = s
        .play_motion(
            h,
            &[track(P::Scale, V::Pair([0.8; 2]), V::Pair([1.; 2])), fade()],
            timing(200),
        )
        .unwrap();
    at(&mut s, t, 100);
    let a = s.sample_motion(id).unwrap();
    assert_eq!(a.tracks[0].value, V::Pair([0.9; 2]));
    assert_eq!(a.tracks[1].value, V::Scalar(0.5));
    assert!(s.play_motion(h, &[fade(), fade()], timing(200)).is_err());
    assert!(
        s.update_motion(
            id,
            &[track(P::Scale, V::Scalar(0.), V::Scalar(1.))],
            timing(0)
        )
        .is_err()
    );
    assert_eq!(s.sample_motion(id).unwrap().tracks.len(), 2);
    let f = s.play_motion(h, &[fade()], timing(0)).unwrap();
    assert_eq!(s.sample_motion(id).unwrap().tracks.len(), 1);
    assert!(s.cancel_motion(f, MotionCancel::Freeze));
    assert!(s.sample_motion(f).is_none());
    let forward = s
        .play_motion(h, &[track(P::Translate, x(0.), x(20.))], timing(200))
        .unwrap();
    at(&mut s, t, 180);
    let a = s.sample_motion(forward).unwrap();
    assert_eq!(a.tracks[0].eased, 0.4);
    assert_eq!(a.tracks[0].value, x(8.));
    let back = s
        .play_motion(
            h,
            &[track(P::Translate, a.tracks[0].value.clone(), x(0.))],
            timing(80),
        )
        .unwrap();
    assert!(s.sample_motion(forward).is_none());
    for (ms, v) in [(220, 4.), (260, 0.)] {
        at(&mut s, t, ms);
        assert_eq!(s.sample_motion(back).unwrap().tracks[0].value, x(v));
    }
    s.remove(h).unwrap();
    assert!(s.sample_motion(back).is_none());
    assert!(s.deadline().is_none());
}
#[test]
fn fill_pause_layers_and_restore() {
    let (mut s, h, t) = fixture();
    let id = s
        .play_motion(
            h,
            &[fade()],
            MotionTiming {
                delay_ns: 10000000,
                iterations: 2.5,
                direction: MotionDirection::Alternate,
                fill: MotionFill::None,
                ..timing(100)
            },
        )
        .unwrap();
    at(&mut s, t, 5);
    assert_eq!(s.sample_motion(id).unwrap().phase, MotionPhase::Before);
    assert_eq!(s.pixels()[1] & 0xffffff, 0xff0000);
    at(&mut s, t, 60);
    s.pause_motion(id, true).unwrap();
    assert!(s.deadline().is_none());
    at(&mut s, t, 160);
    assert_eq!(
        s.sample_motion(id).unwrap().elapsed,
        Duration::from_millis(60)
    );
    s.pause_motion(id, false).unwrap();
    s.set_opacity(h, 0.).unwrap();
    let top = s
        .play_motion(
            h,
            &[fade()],
            MotionTiming {
                layer: 1,
                ..timing(0)
            },
        )
        .unwrap();
    at(&mut s, t, 235);
    assert_eq!(s.pixels()[1] & 0xffffff, 0xff0000);
    assert!(s.cancel_motion(top, MotionCancel::Restore));
    at(&mut s, t, 235);
    assert_eq!(
        s.sample_motion(id).unwrap().tracks[0].value,
        V::Scalar(0.75)
    );
    let middle = s.pixels()[1];
    at(&mut s, t, 360);
    let end = s.pixels()[1];
    assert_ne!(middle, end);
    assert_eq!(s.sample_motion(id).unwrap().tracks[0].value, V::Scalar(0.5));
    s.cancel_motion(id, MotionCancel::Restore);
    s.render().unwrap();
    assert_eq!(end, s.pixels()[1]);
}
#[test]
fn responsive_motion_and_damage() {
    let (mut s, h, t) = fixture();
    let rel = V::Position([MotionLength::fraction(1.), MotionLength::default()]);
    let id = s
        .play_motion(
            h,
            &[
                track(P::Translate, x(0.), rel),
                track(
                    P::Width,
                    V::Length(MotionLength::px(40.)),
                    V::Length(MotionLength::px(80.)),
                ),
                track(
                    P::Background,
                    V::Ink(Ink::Rgb(0xff0000)),
                    V::Ink(Ink::Rgb(0xff)),
                ),
            ],
            timing(100),
        )
        .unwrap();
    at(&mut s, t, 0);
    at(&mut s, t, 50);
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2], 60.);
    assert_eq!(s.hit_test(31, 8), Some(h));
    assert_ne!(s.hit_test(29, 8), Some(h));
    at(&mut s, t, 100);
    assert_eq!(s.pixels()[81] & 0xffffff, 0xff);
    assert_ne!(s.pixels()[31] & 0xffffff, 0xff);
    s.cancel_motion(id, MotionCancel::Restore);
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2], 40.);
    assert_eq!(s.pixels()[1] & 0xffffff, 0xff0000);
    assert_ne!(s.pixels()[81] & 0xffffff, 0xff);
}
#[test]
fn path_shape_validation_and_travel() {
    let (mut s, h, t) = fixture();
    let path = MotionPath {
        start: [0., 0.],
        cubics: vec![[0., 0., 100., 0., 100., 0.]],
        closed: false,
    };
    let offset = |n| V::OffsetPath(path.clone(), n, true);
    s.play_motion(
        h,
        &[track(P::OffsetPath, offset(0.), offset(1.))],
        timing(100),
    )
    .unwrap();
    at(&mut s, t, 50);
    assert_eq!(s.hit_test(51, 10), Some(h));
    assert_ne!(s.hit_test(49, 10), Some(h));
    let v = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(40.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let shape = |w| {
        V::Path(
            vec![MotionPath {
                start: [0., 0.],
                cubics: vec![[w, 0., w, 0., w, 0.], [w, 30., w, 30., w, 30.]],
                closed: true,
            }],
            Ink::Rgb(0x00ff00),
        )
    };
    s.play_motion(v, &[track(P::Path, shape(10.), shape(30.))], timing(100))
        .unwrap();
    assert!(
        s.play_motion(
            v,
            &[track(P::Path, shape(10.), V::Path(vec![path], Ink::Accent))],
            timing(100)
        )
        .is_err()
    );
    at(&mut s, t, 100);
    assert_eq!(s.pixels()[160 * 3 + 56] & 0xffffff, 0x00ff00);
}

#[test]
fn nonlinear_retarget_and_live_base() {
    let (mut s, h, t) = fixture();
    let mut f = fade();
    f.frames[0].easing = Easing::CubicBezier(0.42, 0., 1., 1.);
    let id = s.play_motion(h, &[f.clone()], timing(200)).unwrap();
    at(&mut s, t, 100);
    let a = s.sample_motion(id).unwrap();
    let k = &a.tracks[0];
    assert!((k.eased - 0.315357).abs() < 0.00001);
    s.update_motion(id, &[f], timing(400)).unwrap();
    assert_eq!(s.sample_motion(id).unwrap().tracks[0].linear, 0.25);
    let back = s
        .play_motion(
            h,
            &[track(P::Opacity, k.value.clone(), V::Scalar(0.))],
            MotionTiming {
                duration: Duration::from_secs_f64(0.2 * k.eased),
                ..Default::default()
            },
        )
        .unwrap();
    at(&mut s, t, 163);
    assert_eq!(s.sample_motion(back).unwrap().phase, MotionPhase::Active);
    at(&mut s, t, 164);
    assert_eq!(s.sample_motion(back).unwrap().phase, MotionPhase::After);
    s.set_motion_base(h, P::Opacity, V::Scalar(1.)).unwrap();
    s.cancel_motion(back, MotionCancel::Restore);
    s.render().unwrap();
    assert_eq!(s.pixels()[0] & 0xffffff, 0xff0000);
}
#[test]
fn discrete_images_and_compositor_precision() {
    let (mut s, h, t) = fixture();
    let fill = |ink| BackgroundGradient {
        start: [0., 0.],
        end: [1., 0.],
        stops: [(0., ink), (0.5, ink), (1., ink)],
    };
    let left = V::Gradient(fill(Ink::Rgb(0xffffff)));
    let right = V::DiscreteGradient(fill(Ink::Rgb(0)));
    let id = s
        .play_motion(
            h,
            &[track(P::Gradient, left.clone(), right.clone()), fade()],
            timing(1000),
        )
        .unwrap();
    at(&mut s, t, 499);
    assert_eq!(s.sample_motion(id).unwrap().tracks[0].value, left);
    at(&mut s, t, 500);
    assert_eq!(s.sample_motion(id).unwrap().tracks[0].value, right);
    let original = s.pixels()[5];
    s.set_compositor_opacity(h, true).unwrap();
    s.render().unwrap();
    assert_ne!(original, s.pixels()[5]);
    assert_eq!(s.sample_motion(id).unwrap().tracks[1].value, V::Scalar(0.5));
    s.set_compositor_opacity(h, false).unwrap();
    s.render().unwrap();
    assert_eq!(original, s.pixels()[5]);
}

#[test]
fn gradient_shadows_border_and_spacing() {
    let (mut s, h, t) = fixture();
    let gradient = |i| {
        V::Gradient(BackgroundGradient {
            start: [0., 0.],
            end: [1., 0.],
            stops: [(0., i), (0.5, i), (1., i)],
        })
    };
    let a = Ink::Rgb(0);
    let b = Ink::Rgb(0xffffff);
    let len = |n| V::Length(MotionLength::px(n));
    let id = s
        .play_motion(
            h,
            &[
                track(P::Gradient, gradient(a), gradient(b)),
                track(
                    P::BorderColor,
                    V::BorderColors([a, b, a, b]),
                    V::BorderColors([b, a, b, a]),
                ),
                track(
                    P::Shadow,
                    V::Shadows(vec![]),
                    V::Shadows(vec![Shadow {
                        x: 4.,
                        y: 6.,
                        blur: 2.,
                        spread: 1.,
                        color: a,
                    }]),
                ),
                track(P::MarginLeft, len(0.), len(20.)),
                track(P::PaddingRight, len(0.), len(4.)),
                track(P::Radius, V::Scalar(0.), V::Scalar(4.)),
            ],
            timing(200),
        )
        .unwrap();
    at(&mut s, t, 100);
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[0], 10.);
    let k = s.sample_motion(id).unwrap();
    let V::Shadows(v) = &k.tracks[2].value else {
        panic!()
    };
    assert_eq!((v[0].x, v[0].blur), (2., 1.));
    let V::BorderColors(c) = k.tracks[1].value else {
        panic!()
    };
    assert_eq!(c[0], c[1]);
    at(&mut s, t, 200);
    assert_eq!(s.pixels()[160 * 10 + 40] & 0xffffff, 0xffffff);
    s.cancel_motion(id, MotionCancel::Restore);
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[0], 0.);
    assert_eq!(s.pixels()[160 * 10 + 20] & 0xffffff, 0xff0000);
}
#[test]
fn hidden_resume_and_percent_resize() {
    let (mut s, h, t) = fixture();
    let style = |display| {
        Change::Layout(
            h,
            Box::new(Style {
                display,
                size: Size {
                    width: percent(0.25),
                    height: length(20.),
                },
                ..Default::default()
            }),
        )
    };
    s.apply(vec![style(Display::None)]).unwrap();
    let a = V::Transform(vec![
        MotionTransform::Translate([MotionLength::fraction(1.), MotionLength::px(0.)]),
        MotionTransform::Scale([1., 1.]),
    ]);
    let id = s
        .play_motion(
            h,
            &[track(P::Transform, a.clone(), a)],
            MotionTiming {
                iterations: f64::INFINITY,
                delay_ns: -50000000,
                ..timing(100)
            },
        )
        .unwrap();
    at(&mut s, t, 100);
    assert_ne!(s.hit_test(45, 5), Some(h));
    assert_eq!(s.sample_motion(id).unwrap().tracks[0].linear, 0.5);
    s.apply(vec![style(Display::Flex)]).unwrap();
    at(&mut s, t, 200);
    assert_eq!(s.hit_test(45, 5), Some(h));
    s.resize(320, 80, 1.).unwrap();
    at(&mut s, t, 300);
    assert_ne!(s.hit_test(45, 5), Some(h));
    assert_eq!(s.hit_test(85, 5), Some(h));
    s.set_transform(
        h,
        Affine {
            translate: [10., 0.],
            ..Default::default()
        },
    )
    .unwrap();
    s.cancel_motion(id, MotionCancel::Restore);
    s.render().unwrap();
    assert_eq!(s.hit_test(11, 5), Some(h));
    assert_ne!(s.hit_test(9, 5), Some(h));
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a hardware Skia GPU adapter"]
fn skia_gpu_motion_frames() {
    let mut gpu = SkiaGpuRenderer::new(
        std::env::var("RUVIS_TEST_LUID")
            .ok()
            .map(|v| v.parse().unwrap()),
    )
    .unwrap();
    let make = || {
        let (mut s, h, t) = fixture();
        s.play_motion(
            h,
            &[
                track(P::Translate, x(0.), x(60.)),
                track(P::Scale, V::Pair([1.; 2]), V::Pair([2.; 2])),
                track(P::Rotate, V::Scalar(0.), V::Scalar(std::f32::consts::PI)),
                fade(),
            ],
            timing(200),
        )
        .unwrap();
        (s, t)
    };
    let (mut s, t) = make();
    let (mut reference, start) = make();
    for ms in [0, 50, 100, 150, 200] {
        s.tick(t + Duration::from_millis(ms));
        at(&mut reference, start, ms);
        let cpu = reference.pixels();
        let stats = gpu.render(&mut s, true).unwrap();
        assert!(stats.gpu_fallback.is_none());
        let mut count = 0;
        let mut peak = 0;
        for (l, r) in cpu.iter().zip(s.pixels()) {
            if (l ^ r) & 0xffffff != 0 {
                count += 1;
                for shift in [0, 8, 16] {
                    peak = peak.max(((l >> shift) & 255u32).abs_diff((r >> shift) & 255u32));
                }
            }
        }
        println!(
            "{} {ms}ms diff={count} peak={peak}",
            stats.gpu_renderer.unwrap()
        );
        assert_eq!(
            s.pixels()[160 * 10 + 20 + ms as usize * 60 / 200] & 0xffffff,
            cpu[160 * 10 + 20 + ms as usize * 60 / 200] & 0xffffff
        );
        assert_eq!(count, 0);
    }
    check_edge_coverage(|s| {
        let stats = gpu.render(s, true).unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    });
}

#[test]
fn underlying_values_survive_retarget_and_clear() {
    let (mut s, h, t) = fixture();
    assert_eq!(
        s.motion_base(h, P::Width),
        Some(V::Length(MotionLength::px(40.)))
    );
    s.set_motion_base(h, P::Translate, x(15.)).unwrap();
    let id = s
        .play_motion(h, &[track(P::Translate, x(0.), x(60.))], timing(100))
        .unwrap();
    at(&mut s, t, 50);
    assert_eq!(s.motion_base(h, P::Translate), Some(x(15.)));
    s.clear_motion_transform(h, P::Translate).unwrap();
    assert_eq!(s.motion_base(h, P::Translate), None);
    assert_eq!(s.hit_test(55, 5), Some(h));
    s.cancel_motion(id, MotionCancel::Restore);
    s.render().unwrap();
    assert_eq!(s.hit_test(5, 5), Some(h));
    let mut a = fade();
    a.frames[0].easing = Easing::CubicBezier(1.5, 0., 1., 1.);
    assert_eq!(s.play_motion(h, &[a], timing(100)), Err(Error::Invalid));
}

#[test]
fn synchronized_starts_preserve_live_and_virtual_time() {
    let (mut s, h, t) = fixture();
    for saved in [None, Some(t + Duration::from_secs(3))] {
        s.set_clock_time(saved);
        let previous = s.clock_time();
        assert_eq!(previous, saved);
        if previous.is_none() {
            s.set_clock_time(Some(t));
        }
        let start = s.clock_time().unwrap();
        assert_eq!(start, saved.unwrap_or(t));
        let ids = [
            fade(),
            track(P::Translate, x(0.), x(20.)),
            track(P::Rotate, V::Scalar(0.), V::Scalar(1.)),
        ]
        .map(|tr| s.play_motion(h, &[tr], timing(1000)).unwrap());
        s.set_clock_time(previous);
        assert_eq!(s.clock_time(), saved);
        let elapsed = Duration::from_nanos(123_456_789);
        s.tick(start + elapsed);
        for id in ids {
            assert_eq!(s.presented_motion(id).unwrap().elapsed, elapsed);
        }
        for id in ids {
            assert!(s.cancel_motion(id, MotionCancel::Restore));
        }
        assert_eq!(s.clock_time(), saved.map(|instant| instant + elapsed));
    }
}

#[test]
fn short_deadline_samples_other_owners_on_the_same_frame() {
    let (mut scene, short, start) = fixture();
    let long = scene
        .append(scene.root(), Style::default(), Visual::Empty)
        .unwrap();
    let zoom = scene.play_motion(short, &[fade()], timing(200)).unwrap();
    let spin = scene
        .play_motion(
            long,
            &[track(P::Rotate, V::Scalar(0.), V::Scalar(1.))],
            timing(1000),
        )
        .unwrap();
    scene.set_clock_time(None);
    let first = Duration::from_nanos(185_928_600);
    let end = Duration::from_nanos(200_016_500);
    scene.tick(start + first);
    assert_eq!(scene.tick(start + first + Duration::from_millis(1)), 0);
    scene.tick(start + end);
    for id in [zoom, spin] {
        assert_eq!(scene.presented_motion(id).unwrap().elapsed, end);
    }
    assert_eq!(
        scene.presented_motion(zoom).unwrap().phase,
        MotionPhase::After
    );
    assert_eq!(
        scene.presented_motion(spin).unwrap().phase,
        MotionPhase::Active
    );
    scene.tick(start + Duration::from_millis(235));
    assert_eq!(scene.presented_motion(zoom).unwrap().elapsed, end);
    assert_eq!(
        scene.presented_motion(spin).unwrap().elapsed,
        Duration::from_millis(235)
    );
}

fn check_edge_coverage(mut render: impl FnMut(&mut Scene)) {
    let mut s = Scene::new(128, 96, 1.).unwrap();
    let mut add = |width, height, visual| {
        s.append(
            s.root(),
            Style {
                position: Position::Absolute,
                size: Size {
                    width: length(width),
                    height: length(height),
                },
                inset: Rect {
                    left: length(0.),
                    top: length(0.),
                    right: auto(),
                    bottom: auto(),
                },
                ..Default::default()
            },
            visual,
        )
        .unwrap()
    };
    add(128., 96., Visual::Panel(Ink::Rgb(0xffffff), 0.));
    let h = add(20., 12., Visual::Panel(Ink::Rgb(0), 0.));
    let triangle = add(64., 24., Visual::Empty);
    let p = MotionPath {
        start: [0., 0.],
        cubics: vec![[0., 0., 64., 0., 64., 0.], [64., 0., 32., 24., 32., 24.]],
        closed: true,
    };
    s.set_motion_base(triangle, P::Path, V::Path(vec![p], Ink::Rgb(0)))
        .unwrap();
    s.set_transform(
        h,
        Affine {
            translate: [10.25, 40.75],
            ..Default::default()
        },
    )
    .unwrap();
    render(&mut s);
    let pixel = |x: usize, y: usize| s.pixels()[y * 128 + x] & 0xffffff;
    assert_eq!(pixel(10, 45), 0x404040);
    assert_eq!(pixel(30, 45), 0xbfbfbf);
    assert_eq!(pixel(15, 40), 0xbfbfbf);
    assert_eq!(pixel(15, 52), 0x404040);
    assert_eq!(pixel(1, 1), 0xcccccc);
    assert_eq!(pixel(2, 1), 0x333333);
    assert_eq!(pixel(62, 1), 0xcccccc);
    // The two outer normals meet outside the layout box. The old fringe
    // must be invalidated when the visual is replaced, without moving hits.
    let mut style = Style {
        position: Position::Absolute,
        size: Size {
            width: length(64.),
            height: length(24.),
        },
        ..Default::default()
    };
    style.inset.left = length(16.);
    style.inset.top = length(60.);
    let tip = s.append(s.root(), style, Visual::Empty).unwrap();
    let path = MotionPath {
        start: [0., 14.4],
        cubics: vec![
            [0., 14.4, 44.8, 0., 44.8, 0.],
            [44.8, 0., 51.2, 24., 51.2, 24.],
        ],
        closed: true,
    };
    s.set_motion_base(tip, P::Path, V::Path(vec![path], Ink::Rgb(0x0044dd)))
        .unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[74 * 128 + 15] & 0xffffff, 0xf0f4fd);
    s.apply(vec![Change::Visual(tip, Visual::Empty)]).unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[74 * 128 + 15] & 0xffffff, 0xffffff);
    let bar = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                size: Size {
                    width: length(96.),
                    height: length(32.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0), 0.),
        )
        .unwrap();
    s.set_background_gradient(
        bar,
        Some(BackgroundGradient {
            start: [0., 0.],
            end: [1., 0.],
            stops: [
                (0., Ink::Rgb(0xff0000)),
                (0.5, Ink::Rgb(0x00ff00)),
                (1., Ink::Rgb(0x0000ff)),
            ],
        }),
    )
    .unwrap();
    s.set_gradient_dither(bar, true).unwrap();
    render(&mut s);
    for (x, y, red) in [(8, 6, 209), (0, 7, 252), (16, 7, 167)] {
        assert_eq!((s.pixels()[128 * y + x] >> 16) & 255, red);
    }
    s.set_gradient_dither(bar, false).unwrap();
    render(&mut s);
    assert_eq!((s.pixels()[7 * 128] >> 16) & 255, 252);
    s.set_transform(h, Affine::default()).unwrap();
    render(&mut s);
    assert_eq!(s.pixels()[45 * 128 + 10] & 0xffffff, 0xffffff);
}
#[test]
fn fractional_edges_and_linear_cubic_coverage() {
    check_edge_coverage(|s| {
        s.render().unwrap();
    });
}

#[test]
fn observed_timeline_preserves_skips_pause_and_removal_times() {
    use MotionEventKind::*;
    use std::{cell::RefCell, rc::Rc};
    let (mut s, h, t) = fixture();
    let log = Rc::new(RefCell::new(Vec::new()));
    let out = log.clone();
    s.on_motion_event(move |e| out.borrow_mut().push(e));
    let timing = MotionTiming {
        delay_ns: 10_000_000,
        iterations: 3.5,
        ..timing(100)
    };
    let a = s.play_motion(h, &[fade()], timing).unwrap();
    assert_eq!(log.borrow()[0].phase, MotionPhase::Before);
    at(&mut s, t, 260);
    assert_eq!(log.borrow().last().unwrap().active_ns, 250_000_000);
    s.pause_motion(a, true).unwrap();
    at(&mut s, t, 560);
    assert!(s.cancel_motion(a, MotionCancel::Restore));
    let e = *log.borrow().last().unwrap();
    assert_eq!(
        (e.kind, e.id, e.elapsed, e.active_ns),
        (Cancel, a, Duration::from_millis(260), 250_000_000)
    );
    let b = s.play_motion(h, &[fade()], timing).unwrap();
    s.set_clock_time(Some(t + Duration::from_millis(590)));
    let c = s.play_motion(h, &[fade()], timing).unwrap();
    assert!(
        log.borrow()
            .iter()
            .any(|e| e.id == b && e.kind == Replaced && e.active_ns == 20_000_000)
    );
    at(&mut s, t, 1200);
    let e = *log.borrow().last().unwrap();
    assert_eq!(
        (e.kind, e.id, e.phase, e.active_ns),
        (Sample, c, MotionPhase::After, 350_000_000)
    );
    s.remove(h).unwrap();
    let e = *log.borrow().last().unwrap();
    assert_eq!(
        (e.kind, e.id, e.elapsed),
        (Removed, c, Duration::from_millis(610))
    );
    s.clear_motion_event();
}

#[cfg(windows)]
#[test]
fn positioned_foreground_text_tracks_transform_lifetime() {
    let (mut s, h, start) = fixture();
    let text = s
        .append(
            s.root(),
            Style::default(),
            Visual::Text("Text".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
    s.set_positioned_paint(h, true).unwrap();
    s.set_positioned_paint(text, true).unwrap();
    let stripes = |s: &mut Scene| {
        s.render().unwrap();
        s.pixels()
            .chunks_exact(160)
            .flat_map(|r| &r[80..])
            .filter(|&&p| p & 255 != (p >> 16) & 255)
            .count()
    };
    let style = Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(90.),
            ..Rect::auto()
        },
        ..Default::default()
    };
    s.apply(vec![Change::Layout(text, Box::new(style))])
        .unwrap();
    let original = stripes(&mut s);
    assert!(original > 0);
    let motion = track(P::Translate, x(0.), x(10.));
    let id = s
        .play_motion(h, std::slice::from_ref(&motion), timing(200))
        .unwrap();
    assert_eq!(stripes(&mut s), 0);
    s.set_positioned_paint(text, false).unwrap();
    assert_eq!(stripes(&mut s), original);
    s.set_positioned_paint(text, true).unwrap();
    assert_eq!(stripes(&mut s), 0);
    assert!(s.cancel_motion(id, MotionCancel::Restore));
    assert_eq!(stripes(&mut s), original);
    s.play_motion(h, &[motion], timing(200)).unwrap();
    s.tick(start + Duration::from_millis(50));
    assert_eq!(stripes(&mut s), 0);
    s.tick(start + Duration::from_millis(200));
    assert_eq!(stripes(&mut s), original);
}

#[test]
fn held_identity_restores_static_snapping_and_text() {
    let (mut s, h, start) = fixture();
    s.append(
        h,
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(1.75),
                top: length(0.75),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(37.),
                height: length(18.),
            },
            ..Default::default()
        },
        Visual::Text("Text".into(), 13., 400, Ink::Rgb(0)),
    )
    .unwrap();
    s.render().unwrap();
    let before = s.pixels().to_vec();
    let translation = |v| {
        V::Transform(vec![MotionTransform::Translate([
            MotionLength::px(v),
            MotionLength::px(0.),
        ])])
    };
    let id = s
        .play_motion(
            h,
            &[track(P::Transform, translation(10.), translation(0.))],
            timing(100),
        )
        .unwrap();
    at(&mut s, start, 50);
    assert_ne!(s.pixels(), before);
    at(&mut s, start, 100);
    assert!(s.sample_motion(id).is_some());
    assert!(s.pixels() == before);
}

#[test]
fn animated_field_filters_premultiplied_texels_before_composition() {
    let (mut s, h, t) = fixture();
    s.apply(vec![
        Change::Visual(s.root(), Visual::Panel(Ink::Rgb(0xffffff), 0.)),
        Change::Visual(h, Visual::Empty),
    ])
    .unwrap();
    let fill = PreciseFill {
        field: Field::Linear {
            start: [0., 0.],
            end: [0., 1.],
        },
        stops: vec![(0.5, [0., 0., 1., 1.]), (0.5, [1., 0., 0., 0.])],
        repeat: false,
    };
    s.set_precise_layers(
        h,
        Some(PreciseLayers {
            backgrounds: vec![fill],
            mask: None,
        }),
    )
    .unwrap();
    s.play_motion(
        h,
        &[track(
            P::Rotate,
            V::Scalar(0.),
            V::Scalar(std::f32::consts::FRAC_PI_2),
        )],
        timing(1000),
    )
    .unwrap();
    at(&mut s, t, 0);
    assert_eq!(s.pixels()[9 * 160 + 19], 0xff);
    at(&mut s, t, 500);
    // The inverse rotation maps the sample onto the shared edge. No
    // transparent red may bleed into the filtered blue texel.
    let c = s.pixels()[9 * 160 + 19];
    assert_eq!(c & 255, 255);
    assert_eq!(c >> 16, (c >> 8) & 255);
    assert!((127..=128).contains(&(c >> 16)));
    at(&mut s, t, 1000);
    assert_eq!(s.pixels()[9 * 160 + 19], 0xffffff);
}

#[test]
fn fractional_translation_filters_rounded_fill_in_local_space() {
    let (mut s, h, t) = fixture();
    s.set_decoration(
        h,
        Decoration {
            radii: [10.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.play_motion(h, &[track(P::Translate, x(0.), x(1.))], timing(1000))
        .unwrap();
    at(&mut s, t, 0);
    let blue = |c: u32| c & 255;
    let a = blue(s.pixels()[6]);
    let b = blue(s.pixels()[7]);
    assert_ne!(a, b);
    at(&mut s, t, 500);
    assert!(blue(s.pixels()[7]).abs_diff((a + b) / 2) <= 1);
}

#[test]
fn max_height_caps_layout_and_restores_unbounded_size() {
    let (mut s, h, t) = fixture();
    s.render().unwrap();
    let id = s
        .play_motion(
            h,
            &[track(
                P::MaxHeight,
                V::Length(MotionLength::px(4.)),
                V::Length(MotionLength::fraction(0.25)),
            )],
            timing(100),
        )
        .unwrap();
    at(&mut s, t, 0);
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[3], 4.);
    at(&mut s, t, 50);
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[3], 12.);
    assert_ne!(s.hit_test(5, 15), Some(h));
    assert!(s.cancel_motion(id, MotionCancel::Restore));
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[3], 20.);
    assert_eq!(s.hit_test(5, 15), Some(h));
}

#[cfg(windows)]
#[test]
fn transform_separates_opaque_backing_before_the_moving_child() {
    let mut s = Scene::new(320, 80, 2.).unwrap();
    s.set_compositing_hint(s.root(), true).unwrap();
    let row = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(160.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.set_overflow_visible(row, true, true).unwrap();
    s.set_positioned_paint(row, true).unwrap();
    for (x, visual) in [
        (0., Visual::Text("Before".into(), 14., 400, Ink::Rgb(0))),
        (70., Visual::Panel(Ink::Rgb(0), 0.)),
        (100., Visual::Text("After".into(), 14., 400, Ink::Rgb(0))),
    ] {
        s.append(
            row,
            Style {
                position: Position::Absolute,
                inset: Rect {
                    left: length(x),
                    ..Rect::auto()
                },
                size: Size {
                    width: length(if x == 70. { 10. } else { 60. }),
                    height: length(32.),
                },
                ..Default::default()
            },
            visual,
        )
        .unwrap();
    }
    let moving = s.child_order(row).unwrap().nth(1).unwrap();
    let lcd = |s: &mut Scene| {
        s.render().unwrap();
        [0, 200].map(|x| {
            s.pixels()
                .chunks_exact(320)
                .flat_map(|r| &r[x..x + 120])
                .any(|&p| p & 255 != (p >> 16) & 255)
        })
    };
    assert_eq!(lcd(&mut s), [false, false]);
    let id = s
        .play_motion(moving, &[track(P::Translate, x(0.), x(8.))], timing(200))
        .unwrap();
    assert_eq!(lcd(&mut s), [true, false]);
    assert!(s.cancel_motion(id, MotionCancel::Restore));
    assert_eq!(lcd(&mut s), [false, false]);
}
#[test]
fn retained_hover_distinguishes_motion_and_stationary_pointer_input() {
    for enabled in [false, true] {
        let (mut s, h, t) = fixture();
        s.set_retained_hover(enabled);
        s.play_motion(
            h,
            &[track(P::Translate, x(-80.), x(0.)), fade()],
            timing(100),
        )
        .unwrap();
        at(&mut s, t, 0);
        s.pointer_move(10, 10);
        let old = s.hovered_node();
        assert_ne!(old, Some(h));
        at(&mut s, t, 100);
        assert_eq!(s.hovered_node(), Some(h));
        assert_eq!(
            s.retained_hovered_node(),
            if enabled { old } else { Some(h) }
        );
        s.pointer_move(10, 10);
        assert_eq!(s.retained_hovered_node(), Some(h));
    }
}

#[test]
fn retained_hover_yields_to_input_and_layout() {
    for action in 0..6 {
        let (mut s, h, t) = fixture();
        s.set_retained_hover(true);
        s.play_motion(h, &[track(P::Translate, x(-80.), x(0.))], timing(100))
            .unwrap();
        at(&mut s, t, 0);
        s.pointer_move(10, 10);
        at(&mut s, t, 100);
        assert_ne!(s.retained_hovered_node(), Some(h));
        match action {
            0 => {
                s.dispatch(Input::Down(10, 10));
            }
            1 => {
                s.wheel_xy(10, 10, 0., 1.);
            }
            2 => {
                s.apply(vec![Change::Layout(
                    h,
                    Box::new(Style {
                        size: Size {
                            width: length(50.),
                            height: length(25.),
                        },
                        ..Default::default()
                    }),
                )])
                .unwrap();
                s.render().unwrap();
            }
            3 => s.set_retained_hover(false),
            4 => s.pointer_leave(),
            _ => {
                s.remove(h).unwrap();
                s.render().unwrap();
            }
        }
        assert_eq!(s.retained_hovered_node(), s.hovered_node());
        assert_eq!(s.hovered_node() == Some(h), action < 4);
    }
}

#[test]
fn hover_release_follows_winning_translation_fill() {
    for fill in [
        MotionFill::None,
        MotionFill::Backwards,
        MotionFill::Forwards,
        MotionFill::Both,
    ] {
        let (mut s, h, t) = fixture();
        s.set_retained_hover(true);
        s.play_motion(
            h,
            &[track(P::Translate, x(-60.), x(0.))],
            MotionTiming {
                fill,
                ..timing(100)
            },
        )
        .unwrap();
        at(&mut s, t, 0);
        s.pointer_move(10, 10);
        let old = s.hovered_node();
        at(&mut s, t, 75);
        assert_eq!(s.hovered_node(), Some(h));
        assert_eq!(s.retained_hovered_node(), old);
        at(&mut s, t, 100);
        let held = matches!(fill, MotionFill::Forwards | MotionFill::Both);
        assert_eq!(s.retained_hovered_node(), if held { old } else { Some(h) });
        s.pointer_move(10, 10);
        assert_eq!(s.retained_hovered_node(), Some(h));
    }
}

#[test]
fn losing_translation_end_does_not_release_held_hover() {
    let (mut s, h, t) = fixture();
    s.set_retained_hover(true);
    s.play_motion(
        h,
        &[track(P::Translate, x(-60.), x(0.))],
        MotionTiming {
            fill: MotionFill::None,
            ..timing(150)
        },
    )
    .unwrap();
    let winner = s
        .play_motion(
            h,
            &[track(P::Translate, x(-60.), x(0.))],
            MotionTiming {
                layer: 1,
                ..timing(100)
            },
        )
        .unwrap();
    at(&mut s, t, 0);
    s.pointer_move(10, 10);
    let old = s.hovered_node();
    at(&mut s, t, 100);
    assert_eq!(s.retained_hovered_node(), old);
    at(&mut s, t, 150);
    assert_eq!(s.retained_hovered_node(), old);
    assert!(s.cancel_motion(winner, MotionCancel::Restore));
    s.render().unwrap();
    assert_eq!(s.retained_hovered_node(), Some(h));
}

#[test]
fn translation_preserves_layout_focus_but_not_hits() {
    for enabled in [false, true] {
        let (mut s, h, t) = fixture();
        s.set_scroll_navigation(enabled);
        s.render().unwrap();
        s.dispatch(Input::Focus(h));
        s.play_motion(h, &[track(P::Translate, x(0.), x(-100.))], timing(100))
            .unwrap();
        at(&mut s, t, 100);
        assert_eq!(s.bounds(h).unwrap(), None);
        assert_ne!(s.hit_test(10, 10), Some(h));
        assert_eq!(s.focused(), enabled.then_some(h));
        s.set_visibility(h, Some(false)).unwrap();
        s.render().unwrap();
        assert_eq!(s.focused(), None);
    }
}

#[test]
fn translated_parent_retains_only_pre_transform_clip_candidates() {
    let (mut s, parent, t) = fixture();
    s.set_scroll_navigation(true);
    let button = |s: &mut Scene, left| {
        let h = s
            .append(
                parent,
                Style {
                    position: Position::Absolute,
                    inset: taffy::Rect {
                        left: length(left),
                        right: auto(),
                        top: auto(),
                        bottom: auto(),
                    },
                    size: Size {
                        width: length(10.),
                        height: length(10.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        s.control(h, "Child", Role::Button).unwrap();
        h
    };
    let child = button(&mut s, 0.);
    let outside = button(&mut s, 240.);
    s.render().unwrap();
    s.dispatch(Input::Focus(child));
    assert_eq!(s.focused(), Some(child));
    s.play_motion(parent, &[track(P::Translate, x(0.), x(-60.))], timing(100))
        .unwrap();
    at(&mut s, t, 100);
    assert_eq!(s.focused(), Some(child));
    assert!(s.bounds(child).unwrap().is_none());
    s.dispatch(Input::Focus(outside));
    assert_ne!(s.focused(), Some(outside));
    s.set_inert(parent, true).unwrap();
    assert_ne!(s.focused(), Some(child));
}

#[cfg(windows)]
#[test]
fn integer_translation_keeps_text_on_the_device_grid_without_a_hint() {
    for scale in [1., 2.] {
        let mut scene = Scene::new(320, 180, scale).unwrap();
        let style = Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(12.),
                top: length(32.),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(90.),
                height: length(26.),
            },
            ..Default::default()
        };
        let group = scene.append(scene.root(), style, Visual::Empty).unwrap();
        // Only an unclipped translation can reuse the direct text path.
        scene.set_overflow_visible(group, true, true).unwrap();
        scene
            .append(
                group,
                Style::default(),
                Visual::Text("Share".into(), 14., 400, Ink::Rgb(0x242424)),
            )
            .unwrap();
        scene.render().unwrap();
        let before = scene.pixels().to_vec();
        scene
            .set_transform(
                group,
                Affine {
                    translate: [0., -12.],
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        let strip = |y: f32| (y * scale) as usize * 320;
        let reference = &before[strip(32.)..strip(58.)];
        assert!(reference.iter().any(|pixel| *pixel != reference[0]));
        assert!(reference == &scene.pixels()[strip(20.)..strip(46.)]);

        // Narrow the ancestor over the glyphs. Turning clipping back on must
        // remove the overflow without losing all ink inside the rectangle.
        scene.set_overflow_visible(group, false, false).unwrap();
        let (_, style) = scene.properties(group).unwrap();
        let mut narrow = style.clone();
        narrow.size.width = length(12.);
        scene
            .apply(vec![Change::Layout(group, Box::new(narrow))])
            .unwrap();
        scene.render().unwrap();
        let right = (24. * scale) as usize;
        let pixels = &scene.pixels()[strip(20.)..strip(46.)];
        assert!(
            pixels
                .chunks_exact(320)
                .all(|row| row[right..].iter().all(|p| *p == reference[0]))
        );
        assert!(pixels.iter().any(|p| *p != reference[0]));
    }
}

#[test]
fn promoted_fractional_translation_keeps_fill_under_opaque_rim() {
    let (mut s, h, t) = fixture();
    s.apply(vec![Change::Visual(h, Visual::Panel(Ink::Rgb(0), 0.))])
        .unwrap();
    s.set_compositing_hint(h, true).unwrap();
    let child = s
        .append(
            h,
            Style {
                border: Rect::length(1.),
                size: Size {
                    width: length(20.),
                    height: length(16.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0xffffff), 4.),
        )
        .unwrap();
    s.set_decoration(
        child,
        Decoration {
            border: Some(Ink::Rgb(0)),
            radii: [4.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.play_motion(h, &[track(P::Translate, x(0.), x(1.))], timing(1000))
        .unwrap();
    at(&mut s, t, 0);
    assert_eq!(s.pixels()[8 * 160 + 19] & 255, 0);
    at(&mut s, t, 500);
    // The trailing edge interpolates between a black rim and its black backing.
    assert_eq!(s.pixels()[8 * 160 + 20] & 255, 0);
    assert!((s.pixels()[8 * 160 + 19] & 255).abs_diff(128) <= 1);
}

#[test]
fn scaled_transparent_rim_preserves_fractional_face_coverage() {
    for dpr in [1., 1.25, 1.5, 2.] {
        let mut s = Scene::new(240, 180, dpr).unwrap();
        let backdrop = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(76.),
                        height: length(88.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0), 0.),
            )
            .unwrap();
        s.set_overflow_visible(backdrop, false, false).unwrap();
        s.set_clip_children(backdrop, true).unwrap();
        let panel = s
            .append(
                backdrop,
                Style {
                    position: Position::Absolute,
                    border: Rect::length(1.),
                    size: Size {
                        width: length(96.),
                        height: length(76.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 6.),
            )
            .unwrap();
        s.set_decoration(
            panel,
            Decoration {
                border: Some(Ink::Rgba(0)),
                radii: [6.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        let t = Instant::now();
        s.set_clock_time(Some(t));
        s.play_motion(
            panel,
            &[track(P::Scale, V::Pair([0.6; 2]), V::Pair([1.; 2]))],
            timing(200),
        )
        .unwrap();
        at(&mut s, t, 100);
        let pixel = |x: usize, y: usize| (s.pixels()[y * 240 + x] & 255) as f32;
        let mid = (40. * dpr) as usize;
        for (x_axis, edge) in [(true, 9.6 * dpr), (false, 7.6 * dpr)] {
            let p = edge.floor() as usize;
            let value = if x_axis { pixel(p, mid) } else { pixel(mid, p) };
            let expected = (1. - edge.fract()) * 255.;
            assert!(
                (value - expected).abs() <= 1.,
                "{dpr}x edge {edge} got {value}, expected {expected}"
            );
        }
        let end = (76. * dpr) as usize;
        assert_eq!(pixel(end - 1, mid), 255.);
        assert_eq!(pixel(end, mid), pixel(239, 179));

        // The same face on the device plane must keep the trailing
        // quarter pixel and the leading three quarters after translation.
        at(&mut s, t, 200);
        s.set_transform(
            panel,
            Affine {
                translate: [0., 0.25 / dpr],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let sample = |y: usize| (s.pixels()[y * 240 + mid] & 255) as f32;
        assert!(
            (sample(0) - 191.25).abs() <= 1.,
            "near edge at {dpr}: {}",
            sample(0)
        );
        assert!(
            (sample(end) - 63.75).abs() <= 1.,
            "far edge at {dpr}: {}",
            sample(end)
        );
    }
}

#[cfg(windows)]
#[test]
fn shrinking_labels_snap_after_their_ancestor_transform() {
    let bounds = |x, y, w, h| Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    };
    for dpr in [1., 1.25, 1.5, 2.] {
        let draw = |shift: f32, clip: bool| {
            let mut s = Scene::new(480, 200, dpr).unwrap();
            let viewport = s
                .append(s.root(), bounds(0., 0., 88., 100.), Visual::Empty)
                .unwrap();
            s.set_overflow_visible(viewport, !clip, !clip).unwrap();
            s.set_clip_children(viewport, clip).unwrap();
            let layer = s
                .append(
                    viewport,
                    bounds(12. + shift, 8. + shift, 200., 80.),
                    Visual::Empty,
                )
                .unwrap();
            s.set_overflow_visible(layer, true, true).unwrap();
            let inset = 16. - shift / 0.8;
            let label = s
                .append(
                    layer,
                    bounds(inset, inset, 144., 40.),
                    Visual::Text("Transform".into(), 20., 600, Ink::Rgb(0x242424)),
                )
                .unwrap();
            s.set_overflow_visible(label, true, true).unwrap();
            s.set_text_style(
                label,
                TextStyle {
                    line_height: Some(28.),
                    ..Default::default()
                },
            )
            .unwrap();
            let t = Instant::now();
            s.set_clock_time(Some(t));
            s.play_motion(
                layer,
                &[track(P::Scale, V::Pair([0.6; 2]), V::Pair([1.; 2]))],
                timing(200),
            )
            .unwrap();
            at(&mut s, t, 100);
            assert!(s.pixels().iter().any(|v| v != &s.pixels()[0]));
            s.pixels().to_vec()
        };
        let original = draw(0., false);
        let mut expected = original.clone();
        for row in expected.chunks_mut(480) {
            row[(88. * dpr) as usize..].fill(original[0]);
        }
        assert!(expected != original);
        // One pixel in parent space cancels 1.25 in the scaled box.
        for shift in [1., 2., 3.] {
            let moved = draw(shift, false);
            let different = original
                .iter()
                .zip(moved)
                .filter(|(a, b)| **a != *b)
                .count();
            assert_eq!(different, 0, "dpr={dpr}, shift={shift}");
            assert!(
                draw(shift, true) == expected,
                "clip dpr={dpr}, shift={shift}"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn promoted_scale_rasterizes_shrinking_text_at_device_size() {
    for dpr in [1., 2.] {
        let render = |clip: bool, size: f32, active: bool, hint: bool| {
            let mut s = Scene::new(400, 160, dpr).unwrap();
            let factor = if size == 16. { 0.8 } else { 1. };
            let group = s
                .append(
                    s.root(),
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            left: length(100. - 80. * factor),
                            top: length(40. - 20. * factor),
                            right: auto(),
                            bottom: auto(),
                        },
                        size: Size {
                            width: length(160. * factor),
                            height: length(40. * factor),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.set_compositing_hint(group, hint).unwrap();
            s.set_overflow_visible(group, !clip, !clip).unwrap();
            s.set_clip_children(group, clip).unwrap();
            let label = s
                .append(
                    group,
                    Style {
                        size: Size {
                            width: percent(1.),
                            height: percent(1.),
                        },
                        ..Default::default()
                    },
                    Visual::Text("Sample".into(), size, 600, Ink::Rgb(0x242424)),
                )
                .unwrap();
            let t = Instant::now();
            s.set_clock_time(Some(t));
            s.render().unwrap();
            let layout = s.layout_bounds(label).unwrap();
            if active {
                s.play_motion(
                    group,
                    &[track(P::Scale, V::Pair([0.6; 2]), V::Pair([1.; 2]))],
                    timing(200),
                )
                .unwrap();
                at(&mut s, t, 100);
            } else if size == 20. {
                s.set_transform(
                    group,
                    Affine {
                        scale: [0.8; 2],
                        ..Default::default()
                    },
                )
                .unwrap();
                s.render().unwrap();
            }
            assert_eq!(layout, s.layout_bounds(label).unwrap());
            s.pixels().to_vec()
        };
        let reference = render(false, 16., false, true);
        assert!(reference.iter().any(|p| *p != reference[0]));
        for clip in [false, true] {
            let animated = render(clip, 20., true, true);
            assert!(
                animated == reference,
                "dpr={dpr}, clip={clip}, different={}",
                animated
                    .iter()
                    .zip(&reference)
                    .filter(|(a, b)| a != b)
                    .count()
            );
            assert!(render(clip, 20., false, true) == render(clip, 20., false, false));
        }
    }
}

#[test]
fn phase_edges_follow_device_axis_and_require_promoted_text() {
    for dpr in [1., 2.] {
        for horizontal in [false, true] {
            for (hint, text, clip) in [
                (true, true, false),
                (false, true, false),
                (true, false, false),
                (true, true, true),
            ] {
                let mut s = Scene::new(128, 128, dpr).unwrap();
                let parent = s
                    .append(
                        s.root(),
                        Style {
                            size: Size {
                                width: length(if clip && !horizontal { 32. } else { 56. }),
                                height: length(if clip && horizontal { 32. } else { 56. }),
                            },
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0), 0.),
                    )
                    .unwrap();
                let bar = s
                    .append(
                        parent,
                        Style {
                            position: Position::Absolute,
                            inset: Rect {
                                left: length(8.),
                                top: length(8.),
                                right: auto(),
                                bottom: auto(),
                            },
                            size: Size {
                                width: length(36.),
                                height: length(36.),
                            },
                            border: Rect::length(1.),
                            ..Default::default()
                        },
                        Visual::Panel(Ink::Rgb(0x666666), 4.),
                    )
                    .unwrap();
                s.set_decoration(
                    bar,
                    Decoration {
                        border: Some(Ink::Rgb(0xffffff)),
                        radii: [4.; 4],
                        ..Default::default()
                    },
                )
                .unwrap();
                s.set_compositing_hint(bar, hint).unwrap();
                if text {
                    s.append(
                        bar,
                        Style::default(),
                        Visual::Text("x".into(), 10., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                }
                if clip {
                    s.set_clip_children(parent, true).unwrap();
                    s.set_overflow_visible(parent, false, false).unwrap();
                }
                let t = Instant::now();
                s.set_clock_time(Some(t));
                let shift = |n: f32| {
                    let mut values = [MotionLength::default(); 2];
                    values[usize::from(!horizontal)] = MotionLength::px(n / dpr);
                    V::Position(values)
                };
                s.play_motion(
                    bar,
                    &[MotionTrack {
                        property: P::Translate,
                        frames: vec![
                            key(0., shift(-1.)),
                            key(0.5, shift(1.)),
                            key(1., shift(-1.)),
                        ],
                    }],
                    timing(1000),
                )
                .unwrap();
                let pixel = |scene: &Scene, axis: usize, cross: usize| {
                    let (x, y) = if horizontal {
                        (axis, cross)
                    } else {
                        (cross, axis)
                    };
                    scene.pixels()[128 * y + x] & 255
                };
                for (ms, delta) in [(100, -1), (250, 0), (350, 0), (650, 0), (750, 0), (900, -1)] {
                    at(&mut s, t, ms);
                    let first = (8. * dpr) as i32 + delta;
                    let last = first + (36. * dpr) as i32;
                    let expected = if ms == 250 || ms == 750 {
                        [255, 0]
                    } else if !hint || !text {
                        // Preserve the unpromoted and text-free paths.
                        if !hint {
                            [177, 126]
                        } else if dpr == 1. {
                            [157, 102]
                        } else {
                            [153, 102]
                        }
                    } else if dpr == 1. {
                        [94, 76]
                    } else {
                        [92, 102]
                    };
                    for (axis, value) in [first, last].into_iter().zip(expected) {
                        let actual = pixel(&s, axis as usize, (26. * dpr) as usize);
                        assert!(
                            actual.abs_diff(value) <= 2,
                            "{dpr} {horizontal} {hint} {text} {ms} {axis}: {actual} vs {value}"
                        );
                    }
                    assert_eq!(pixel(&s, first as usize, (8. * dpr) as usize), 0);
                    let outside = pixel(&s, first as usize, (36. * dpr) as usize);
                    if clip {
                        assert_eq!(outside, pixel(&s, 0, (36. * dpr) as usize));
                    } else {
                        assert!(outside.abs_diff(expected[0]) <= 2);
                    }
                }
            }
        }
    }
}

#[test]
fn extra_hover_translation_after_eligibility() {
    let (mut s, h, t) = fixture();
    s.set_retained_hover(true);
    s.set_pointer_events(h, false).unwrap();
    at(&mut s, t, 0);
    s.pointer_move(10, 10);
    let prior = s.hovered_node();
    s.set_pointer_events(h, true).unwrap();
    assert_eq!(s.retained_hovered_node(), prior);
    s.play_motion(h, &[track(P::Translate, x(0.), x(80.))], timing(100))
        .unwrap();
    at(&mut s, t, 50);
    assert_ne!(s.hovered_node(), Some(h));
    assert_eq!(s.retained_hovered_node(), prior);
}

#[test]
fn zero_depth_translation_retains_source_across_tracks_and_restore() {
    use MotionTransform::{Translate, Translate3d};
    let (mut s, h, t) = fixture();
    let base = V::Transform(vec![Translate3d([
        MotionLength::fraction(0.5),
        MotionLength::default(),
    ])]);
    s.set_motion_base(h, P::Transform, base.clone()).unwrap();
    let translate = |x| [MotionLength::px(x), MotionLength::default()];
    let two = V::Transform(vec![Translate(translate(4.))]);
    let three = V::Transform(vec![Translate3d(translate(16.))]);
    let id = s
        .play_motion(
            h,
            &[
                track(P::Transform, two.clone(), three.clone()),
                track(P::Translate, x(2.), x(2.)),
            ],
            MotionTiming {
                fill: MotionFill::Both,
                ..timing(100)
            },
        )
        .unwrap();
    for (ms, expected, left) in [
        (0, two, 6),
        (50, V::Transform(vec![Translate3d(translate(10.))]), 12),
        (100, three, 18),
    ] {
        at(&mut s, t, ms);
        assert_eq!(s.presented_motion(id).unwrap().tracks[0].value, expected);
        assert_eq!(s.motion_base(h, P::Transform), Some(base.clone()));
        assert_eq!(s.hit_test(left, 10), Some(h));
        assert_ne!(s.hit_test(left - 1, 10), Some(h));
    }
    assert!(s.cancel_motion(id, MotionCancel::Restore));
    s.render().unwrap();
    assert_eq!(s.hit_test(20, 10), Some(h));
    assert_ne!(s.hit_test(19, 10), Some(h));
    assert!(
        s.set_motion_base(
            h,
            P::Transform,
            V::Transform(vec![Translate3d(translate(f32::NAN))])
        )
        .is_err()
    );
    assert!(
        s.play_motion(
            h,
            &[track(
                P::Transform,
                base.clone(),
                V::Transform(vec![MotionTransform::Rotate(0.)])
            )],
            timing(50)
        )
        .is_err()
    );
    assert_eq!(s.motion_base(h, P::Transform), Some(base));
}

#[cfg(windows)]
#[test]
fn filtered_translation_clips_only_at_its_own_text_surface_edges() {
    use MotionTransform::{Translate, Translate3d};
    // A zero-radius filter isolates the coverage from the blur kernel.
    for dpr in [1., 1.25, 1.5, 2.] {
        for horizontal in [false, true] {
            let mut s = Scene::new(144, 144, dpr).unwrap();
            let parent = s
                .append(
                    s.root(),
                    Style {
                        size: Size {
                            width: length(68.),
                            height: length(68.),
                        },
                        ..Default::default()
                    },
                    Visual::Panel(Ink::Rgb(0), 0.),
                )
                .unwrap();
            let absolute = |x, y, w, h| Style {
                position: Position::Absolute,
                inset: Rect {
                    left: length(x),
                    top: length(y),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(w),
                    height: length(h),
                },
                ..Default::default()
            };
            let h = s
                .append(
                    parent,
                    absolute(12., 12., 40., 40.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            s.set_overflow_visible(h, true, true).unwrap();
            s.set_layer_style(
                h,
                Some(LayerStyle {
                    filters: vec![Effect::Blur(0.)],
                    ..Default::default()
                }),
            )
            .unwrap();
            let text = s
                .append(
                    h,
                    absolute(14., 14., 14., 14.),
                    Visual::Text("T".into(), 10., 400, Ink::Rgb(0)),
                )
                .unwrap();
            let t = Instant::now();
            s.set_clock_time(Some(t));
            let shift = |n: f32| {
                let mut p = [MotionLength::default(); 2];
                p[usize::from(!horizontal)] = MotionLength::px(n / dpr);
                V::Position(p)
            };
            let id = s
                .play_motion(h, &[track(P::Translate, shift(0.), shift(1.))], timing(100))
                .unwrap();
            let read = |scene: &Scene| {
                let byte = |i: usize| {
                    let j = (20. * dpr) as usize;
                    let (x, y) = if horizontal { (i, j) } else { (j, i) };
                    scene.pixels()[144 * y + x] & 255
                };
                [byte((12. * dpr) as usize), byte((52. * dpr) as usize)]
            };
            let check = |scene: &mut Scene, expected: [u32; 2]| {
                scene.render().unwrap();
                let actual = read(scene);
                assert!(
                    actual
                        .into_iter()
                        .zip(expected)
                        .all(|(a, b)| a.abs_diff(b) <= 1),
                    "{dpr} {horizontal} {actual:?} vs {expected:?}"
                );
            };
            let zero = [MotionLength::default(); 2];
            let depth = V::Transform(vec![Translate3d(zero)]);
            let flat = V::Transform(vec![Translate(zero)]);
            s.set_motion_base(parent, P::Transform, depth.clone())
                .unwrap();
            s.set_motion_base(h, P::Transform, flat.clone()).unwrap();
            at(&mut s, t, 75);
            check(&mut s, [64, 191]);
            s.set_motion_base(h, P::Transform, depth.clone()).unwrap();
            // The leading quad covers 1/4, the trailing quad covers 3/4.
            // A source boundary applies coverage twice, an interior edge once.
            check(&mut s, [16, 143]);
            let mut bordered = absolute(12., 12., 40., 40.);
            bordered.border = Rect::length(1.);
            s.apply(vec![Change::Layout(h, Box::new(bordered))])
                .unwrap();
            s.set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgba(0)),
                    radii: [4.; 4],
                    ..Default::default()
                },
            )
            .unwrap();
            check(&mut s, [16, 143]);
            s.set_opacity(text, 0.).unwrap();
            check(&mut s, [64, 191]);
            s.set_opacity(text, 1.).unwrap();
            let rect = |offset| {
                if horizontal {
                    absolute(offset, 25., 8., 8.)
                } else {
                    absolute(25., offset, 8., 8.)
                }
            };
            let extra = s
                .append(h, rect(36.), Visual::Panel(Ink::Rgb(0x888888), 0.))
                .unwrap();
            check(&mut s, [16, 191]);
            s.apply(vec![Change::Layout(extra, Box::new(rect(-4.)))])
                .unwrap();
            check(&mut s, [64, 143]);
            s.set_overflow_visible(h, false, false).unwrap();
            check(&mut s, [16, 143]);
            s.set_motion_base(h, P::Transform, flat).unwrap();
            check(&mut s, [64, 191]);
            // A requested compositing hint has its own raster policy.
            s.set_compositing_hint(h, true).unwrap();
            s.render().unwrap();
            let hinted = read(&s);
            s.set_motion_base(h, P::Transform, depth).unwrap();
            check(&mut s, hinted);
            s.set_compositing_hint(h, false).unwrap();
            at(&mut s, t, 100);
            // Default forwards fill holds the last pixel until explicitly restored.
            check(&mut s, [0, 255]);
            assert!(s.cancel_motion(id, MotionCancel::Restore));
            check(&mut s, [255, 0]);
        }
    }
}

#[cfg(windows)]
#[test]
fn filtered_motion_rasterizes_clipped_labels_and_child_borders_at_device_phase() {
    fn frame(
        scale: f32,
        horizontal: bool,
        hint: bool,
        clipped: bool,
        tight: bool,
    ) -> Vec<Vec<u32>> {
        let mut s = Scene::new(224, 144, scale).unwrap();
        let absolute = |x, y, w, h| Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(h),
            },
            ..Default::default()
        };
        let h = s
            .append(
                s.root(),
                absolute(4., 4., 98., 58.),
                Visual::Panel(Ink::Rgb(0x999999), 4.),
            )
            .unwrap();
        s.set_overflow_visible(h, true, true).unwrap();
        s.set_layer_style(
            h,
            Some(LayerStyle {
                filters: vec![Effect::Blur(0.)],
                ..Default::default()
            }),
        )
        .unwrap();
        s.set_compositing_hint(h, hint).unwrap();
        let mut st = if tight {
            absolute(40., 20., 16., 16.)
        } else {
            absolute(8., 12., 80., 32.)
        };
        st.border = Rect::length(1.);
        let r = if tight { 8. } else { 4. };
        let row = s
            .append(h, st, Visual::Panel(Ink::Rgb(0xffffff), r))
            .unwrap();
        s.set_decoration(
            row,
            Decoration {
                border: Some(Ink::Rgb(0x555555)),
                radii: [r; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_overflow_visible(row, !clipped, !clipped).unwrap();
        s.set_clip_children(row, clipped).unwrap();
        let (bounds, word, size) = if tight {
            (absolute(-8., -10., 72., 36.), "\u{2588}\u{2588}", 30.)
        } else {
            (absolute(13.5, 5., 54., 20.), "Glyphs", 14.)
        };
        let label = s
            .append(
                row,
                bounds,
                Visual::Text(word.into(), size, 600, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_text_style(
            label,
            TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(if tight { 36. } else { 20. }),
                ..Default::default()
            },
        )
        .unwrap();
        let t = Instant::now();
        s.set_clock_time(Some(t));
        let shift = |v| {
            let mut p = [MotionLength::default(); 2];
            p[usize::from(!horizontal)] = MotionLength::px(v / scale);
            V::Position(p)
        };
        s.play_motion(h, &[track(P::Translate, shift(2.), shift(0.))], timing(100))
            .unwrap();
        let mut frames = Vec::new();
        for ms in [50, 80] {
            at(&mut s, t, ms);
            frames.push(s.pixels().to_vec());
            if tight {
                s.set_opacity(label, 0.).unwrap();
                s.render().unwrap();
                frames.push(s.pixels().to_vec());
                s.set_opacity(label, 1.).unwrap();
            }
        }
        frames
    }
    for scale in [1., 2.] {
        for horizontal in [false, true] {
            // An explicit promotion already rasterizes descendants at device phase.
            // Compare only the interior; outer edge ownership is independent.
            let promoted = frame(scale, horizontal, true, true, false);
            for clip in [false, true] {
                let plain = frame(scale, horizontal, false, clip, false);
                for (a, b) in plain.iter().zip(&promoted) {
                    let mut dark = 0;
                    for y in (12. * scale) as usize..(54. * scale) as usize {
                        let start = 224 * y + (9. * scale) as usize;
                        let end = 224 * y + (98. * scale) as usize;
                        assert_eq!(&a[start..end], &b[start..end]);
                        dark += a[start..end].iter().filter(|&&p| p & 255 < 64).count();
                    }
                    assert!(dark > 0);
                }
            }
            // Overfill a circular padding clip. Compare against the same scene
            // with the label hidden to isolate actual glyph writes.
            let frames = frame(scale, horizontal, false, true, true);
            for (pair, delta) in frames.chunks_exact(2).zip([1., 0.4]) {
                let x = 52. * scale + if horizontal { delta } else { 0. };
                let y = 32. * scale + if horizontal { 0. } else { delta };
                let mut ink = 0;
                for (i, (a, b)) in pair[0].iter().zip(&pair[1]).enumerate() {
                    if a != b {
                        let dx = (i % 224) as f32 + 0.5 - x;
                        let dy = (i / 224) as f32 + 0.5 - y;
                        assert!(dx.hypot(dy) <= 7. * scale + 1.);
                        ink += 1;
                    }
                }
                assert!(ink > 0);
            }
        }
    }
}
