#![cfg(feature = "ui")]
use ruvis::ui::{RowPatch::*, taffy::prelude::*, *};
fn list(data: &[(u64, f32)], controls: bool) -> (Scene, Handle) {
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(160.),
                    height: length(100.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.keyed_list(h, data, move |s, root, k| {
        let c = s.append(
            root,
            Style {
                size: Size {
                    width: length(90.),
                    height: length(12.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb((k as u32 * 73) & 0xffffff), 0.),
        )?;
        if controls {
            s.control(c, "Item", Role::Button)?;
        }
        Ok(())
    })
    .unwrap();
    s.render().unwrap();
    (s, h)
}
#[test]
fn atomic_anchor_and_offscreen() {
    let data: Vec<_> = (0..1000).map(|i| (i, 20.)).collect();
    let (mut s, h) = list(&data, false);
    s.scroll_to(h, 202.5).unwrap();
    s.render().unwrap();
    let row = s.keyed_row(h, 10).unwrap();
    let counts = s.lifecycle_counts();
    s.patch_keyed(
        h,
        &[Resize {
            key: 900,
            height: 12.5,
        }],
    )
    .unwrap();
    assert_eq!(s.row_stats(h).unwrap().skipped, 1);
    let st = s.render().unwrap();
    assert_eq!((st.layout_passes, st.collected, st.painted), (0, 0, 0));
    assert_eq!(counts, s.lifecycle_counts());
    let before = s.scroll_range(h);
    for bad in [
        Resize {
            key: 90,
            height: f32::NAN,
        },
        Move {
            key: 11,
            index: 1000,
        },
        Remove { key: 2001 },
        Insert {
            index: 3,
            key: 10,
            height: 15.,
        },
    ] {
        assert!(
            s.patch_keyed(
                h,
                &[
                    Resize {
                        key: 1,
                        height: 44.
                    },
                    bad
                ]
            )
            .is_err()
        );
        assert_eq!(s.scroll_range(h), before);
    }
    s.patch_keyed(
        h,
        &[
            Resize {
                key: 1,
                height: 44.5,
            },
            Insert {
                index: 3,
                key: 3000,
                height: 12.25,
            },
            Move { key: 900, index: 0 },
            Remove { key: 0 },
        ],
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(
        s.scroll_range(h).unwrap().0,
        202.5 + 24.5 + 12.25 + 12.5 - 20.
    );
    assert_eq!(s.keyed_row(h, 10), Some(row));
}
#[test]
fn pool_round_trip_and_release() {
    let data: Vec<_> = (0..100).map(|i| (i, 20.)).collect();
    for controls in [false, true] {
        let (mut s, h) = list(&data, controls);
        let pixels = s.pixels().to_vec();
        s.set_row_cache_limit(h, 5).unwrap();
        let first = s.keyed_row(h, 0).unwrap();
        let child = s.child_order(first).unwrap().next().unwrap();
        if controls {
            s.dispatch(Input::Focus(child));
        }
        s.scroll_to(h, 100.).unwrap();
        s.render().unwrap();
        assert_eq!(s.keyed_row(h, 0), None);
        if controls {
            assert!(s.bounds(first).is_err());
            assert_ne!(s.focused(), Some(child));
            assert_eq!(s.row_stats(h).unwrap().parked, 0);
        } else {
            assert_eq!(s.parked_row(h, 0), Some(first));
            assert_eq!(s.bounds(child).unwrap(), None);
        }
        s.scroll_to(h, 0.).unwrap();
        s.render().unwrap();
        assert_eq!(s.keyed_row(h, 0) == Some(first), !controls);
        if !controls {
            assert!(pixels == s.pixels());
            assert_eq!(s.row_stats(h).unwrap().hits, 5);
        }
        s.set_row_cache_limit(h, 0).unwrap();
        s.render().unwrap();
        assert_eq!(s.row_stats(h).unwrap().parked, 0);
    }
}
#[test]
fn incremental_matches_snapshot() {
    let mut data: Vec<_> = (0..600).map(|i| (i, 20.)).collect();
    let (mut a, h) = list(&data, false);
    let (mut b, k) = list(&data, false);
    for i in 0..800 {
        let j = i * 137 % data.len();
        let op = match i % 4 {
            0 => {
                let height = 13.25 + (i % 23) as f32;
                data[j].1 = height;
                Resize {
                    key: data[j].0,
                    height,
                }
            }
            1 => {
                let key = 1000 + i as u64;
                data.insert(j, (key, 25.5));
                Insert {
                    index: j,
                    key,
                    height: 25.5,
                }
            }
            2 => {
                let index = (i * 13) % data.len();
                let old = data.remove(j);
                data.insert(index, old);
                Move { key: old.0, index }
            }
            _ => Remove {
                key: data.remove(j).0,
            },
        };
        a.patch_keyed(h, &[op]).unwrap();
        b.update_keyed(k, &data).unwrap();
        if i % 7 == 0 {
            for (scene, owner) in [(&mut a, h), (&mut b, k)] {
                scene
                    .scroll_to_key(owner, data[j % data.len()].0, ListAlign::Start)
                    .unwrap();
            }
        }
        a.render().unwrap();
        b.render().unwrap();
        assert_eq!(a.scroll_range(h), b.scroll_range(k), "step {i}");
        assert!(a.pixels() == b.pixels(), "step {i}");
    }
    assert!(a.row_stats(h).unwrap().compactions > 0);
}
