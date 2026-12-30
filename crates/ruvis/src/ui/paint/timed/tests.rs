use super::*;
use std::time::{Duration, Instant};
use taffy::prelude::{Position, auto, length};

fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: taffy::Rect {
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
    }
}

fn track(property: MotionProperty, from: MotionValue, to: MotionValue) -> MotionTrack {
    MotionTrack {
        property,
        frames: std::vec![
            MotionKey {
                offset: 0.,
                value: from,
                easing: Easing::Linear
            },
            MotionKey {
                offset: 1.,
                value: to,
                easing: Easing::Linear
            },
        ],
    }
}

fn opacity() -> MotionTrack {
    track(
        MotionProperty::Opacity,
        MotionValue::Scalar(0.),
        MotionValue::Scalar(1.),
    )
}

fn text() -> Visual {
    Visual::Text("Alignment test".into(), 14., 400, Ink::Rgb(0x242424))
}

#[test]
fn held_motion_uses_the_opaque_extent_after_a_viewport() {
    for scale in [1, 2] {
        for (radius, gap, vector, expected) in [
            (4., 1., true, true),
            (4., 2., true, false),
            (0., 1., true, false),
            (4., 1., false, false),
        ] {
            let mut s = Scene::new(260 * scale, 100 * scale, scale as f32).unwrap();
            let start = Instant::now();
            s.set_clock_time(Some(start));
            let h = s
                .append(
                    s.root(),
                    at(10., 50., 240., 36.),
                    Visual::Panel(Ink::Rgb(0xf5f5f5), radius),
                )
                .unwrap();
            let prefix = if vector {
                Visual::Vector(Vector::line([1., 1.], [16., 16.], 1., Ink::Rgb(0)).unwrap())
            } else {
                Visual::Panel(Ink::Rgb(0), 0.)
            };
            s.append(h, at(12., 8., 20., 20.), prefix).unwrap();
            let block = s
                .append(h, at(40., 8., 200. - gap, 20.), Visual::Empty)
                .unwrap();
            let label = s.append(block, at(0., 0., 160., 20.), text()).unwrap();
            s.render().unwrap();
            let initial = s.pixels().to_vec();
            assert!(!s.nodes[&label.1].gray_foreground);
            let time = MotionTiming {
                duration: Duration::from_millis(250),
                ..Default::default()
            };
            let shift = |y| MotionValue::Position([MotionLength::default(), MotionLength::px(y)]);
            let id = s
                .play_motion(
                    h,
                    &[
                        opacity(),
                        track(MotionProperty::Translate, shift(-36.), shift(0.)),
                    ],
                    time,
                )
                .unwrap();
            for ms in [100, 250, 400] {
                s.tick(start + Duration::from_millis(ms));
                s.render().unwrap();
                assert_eq!(
                    s.nodes[&label.1].gray_foreground, expected,
                    "{scale} {radius} {gap} {vector} {ms}"
                );
            }
            assert!(s.cancel_motion(id, MotionCancel::Restore));
            s.render().unwrap();
            assert!(!s.nodes[&label.1].gray_foreground);
            assert!(initial == s.pixels());
        }
    }
}

#[test]
fn opacity_fill_respects_child_coverage_and_shadow_extent() {
    for (radius, spread, gray) in [(0., 0., false), (4., 0., true), (0., 4., true)] {
        let mut s = Scene::new(260, 100, 1.).unwrap();
        let start = Instant::now();
        s.set_clock_time(Some(start));
        let layer = s
            .append(s.root(), at(10., 10., 240., 44.), Visual::Empty)
            .unwrap();
        let child = s
            .append(
                layer,
                at(0., 0., 240., 44.),
                Visual::Panel(Ink::Rgb(0xffffff), radius),
            )
            .unwrap();
        if spread > 0. {
            s.set_box_shadows(
                child,
                &[Shadow {
                    spread,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
        }
        let label = s.append(child, at(12., 12., 200., 20.), text()).unwrap();
        let timing = MotionTiming {
            duration: Duration::from_millis(1),
            delay_ns: 200_000_000,
            fill: MotionFill::Both,
            ..Default::default()
        };
        let id = s.play_motion(layer, &[opacity()], timing).unwrap();
        s.tick(start + Duration::from_millis(201));
        s.render().unwrap();
        assert_eq!(s.nodes[&label.1].gray_foreground, gray);
        assert!(s.cancel_motion(id, MotionCancel::Restore));
        s.play_motion(
            layer,
            &[opacity()],
            MotionTiming {
                fill: MotionFill::None,
                ..timing
            },
        )
        .unwrap();
        s.tick(start + Duration::from_millis(500));
        s.render().unwrap();
        assert!(!s.nodes[&label.1].gray_foreground);
    }
}
