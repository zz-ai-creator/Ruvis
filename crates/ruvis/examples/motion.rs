//! A live timeline probe. Readback is enabled only to validate this example.
use MotionProperty as P;
use MotionValue as V;
use ruvis::ui::{taffy::prelude::*, *};
use std::{cell::Cell, rc::Rc, time::Duration};
fn track(property: P, a: V, b: V) -> MotionTrack {
    let key = |offset, value| MotionKey {
        offset,
        value,
        easing: Easing::Linear,
    };
    MotionTrack {
        property,
        frames: vec![key(0., a), key(1., b)],
    }
}
fn main() {
    let mut scene = Scene::new(400, 160, 1.).unwrap();
    let mut panel = |x, y, w, h, color| {
        scene
            .append(
                scene.root(),
                Style {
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
                },
                Visual::Panel(Ink::Rgb(color), 0.),
            )
            .unwrap()
    };
    panel(0., 0., 400., 160., 0xffffff);
    let spin = panel(24., 64., 52., 12., 0x004080);
    let fade = panel(100., 50., 48., 48., 0x0000ff);
    let slide = panel(188., 58., 32., 32., 0x008000);
    let dialog = panel(294., 40., 72., 72., 0xcc0022);
    #[cfg(feature = "skia-gpu")]
    let adapter = std::env::args().nth(1).map(|s| s.parse::<u64>().unwrap());
    #[cfg(feature = "skia-gpu")]
    {
        scene.prefer_skia_gpu(adapter.is_some());
        scene.set_skia_gpu_adapter(adapter);
        scene.set_skia_gpu_readback(true);
    }
    scene.set_direct_present(false);
    let ids = Rc::new(Cell::new(None::<[ClockId; 4]>));
    let shared = ids.clone();
    let mut count = 0;
    let mut samples = 0;
    let mut finished = false;
    let mut reversed = false;
    let mut colors = std::collections::BTreeSet::new();
    ruvis::desktop::run_with_frame_at_scale(
        "Motion",
        scene,
        1.,
        |_, _| {},
        move |s| {
            let timing = |ms| MotionTiming {
                duration: Duration::from_millis(ms),
                ..Default::default()
            };
            let pos = |x| V::Position([MotionLength::px(x), MotionLength::default()]);
            if let Some([a, b, c, d]) = shared.get() {
                if !reversed {
                    let current = s.sample_motion(c).unwrap();
                    let sample = &current.tracks[0];
                    if sample.linear >= 0.4 {
                        let back = s
                            .play_motion(
                                slide,
                                &[track(P::Translate, sample.value.clone(), pos(0.))],
                                MotionTiming {
                                    duration: Duration::from_secs_f64(sample.eased),
                                    ..Default::default()
                                },
                            )
                            .unwrap();
                        shared.set(Some([a, b, back, d]));
                        reversed = true;
                    }
                }
            } else {
                let alpha = track(P::Opacity, V::Scalar(0.), V::Scalar(1.));
                let a = s
                    .play_motion(
                        spin,
                        &[track(
                            P::Rotate,
                            V::Scalar(0.),
                            V::Scalar(std::f32::consts::TAU),
                        )],
                        timing(1000),
                    )
                    .unwrap();
                let b = s
                    .play_motion(fade, std::slice::from_ref(&alpha), timing(1000))
                    .unwrap();
                let c = s
                    .play_motion(
                        slide,
                        &[track(P::Translate, pos(0.), pos(36.))],
                        timing(1000),
                    )
                    .unwrap();
                let d = s
                    .play_motion(
                        dialog,
                        &[track(P::Scale, V::Pair([0.8; 2]), V::Pair([1.; 2])), alpha],
                        timing(1000),
                    )
                    .unwrap();
                let group = [a, b, c, d];
                // Compile the shaders and present the initial frame before starting the clock.
                for id in group {
                    s.pause_motion(id, true).unwrap();
                }
                s.timer(spin, Duration::from_millis(1), false, move |s, _| {
                    for id in group {
                        s.pause_motion(id, false).unwrap();
                    }
                })
                .unwrap();
                shared.set(Some(group));
            }
        },
        |s, _stats, wake| {
            #[cfg(feature = "skia-gpu")]
            {
                assert_eq!(
                    adapter.is_some(),
                    _stats.gpu_renderer.is_some(),
                    "{:?}",
                    _stats.gpu_fallback
                );
                if count == 0 {
                    println!("backend {:?}", _stats.gpu_renderer)
                }
            }
            let [a, b, c, d] = ids.get().unwrap().map(|id| s.presented_motion(id).unwrap());
            let linear = b.tracks[0].linear;
            let rgb = s.pixels()[70 * 400 + 120] & 0xffffff;
            colors.insert(rgb);
            if linear > 0. && linear < 1. {
                samples += 1;
            }
            assert_eq!(rgb & 255, 255);
            assert_eq!(d.tracks[0].linear, d.tracks[1].linear);
            println!(
                "{} ns angle={:?} alpha={linear} rgb={rgb:06x} position={:?} scale={:?}",
                b.elapsed.as_nanos(),
                a.tracks[0].value,
                c.tracks[0].value,
                d.tracks[0].value
            );
            count += 1;
            if [a, b, c, d].iter().all(|s| s.phase == MotionPhase::After) {
                assert_eq!(rgb, 255);
                finished = true;
                wake.close();
            }
        },
    )
    .unwrap();
    assert!(finished && samples > 0 && colors.len() > 2);
    println!("frames={count} active={samples} colors={}", colors.len());
}
