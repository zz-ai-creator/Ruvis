#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::time::{Duration, Instant};
fn viewport() -> (Scene, Handle) {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(320.),
                    height: length(240.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    (s, h)
}
#[test]
fn lazy_range_and_directory() {
    let (mut s, h) = viewport();
    assert!(
        s.keyed_range(h, u64::MAX, 2, 24., |_, _, _| Ok(()))
            .is_err()
    );
    s.keyed_range(h, 0, 1_000_000, 24., |_, _, _| Ok(()))
        .unwrap();
    assert_eq!(s.keyed_visible_range(h), Some(0..0));
    s.render().unwrap();
    assert_eq!(s.keyed_visible_range(h), Some(0..10));
    assert_eq!(s.row_stats(h).unwrap().index_payload_bytes, 0);
    for i in 0..1100 {
        s.patch_keyed(
            h,
            &[RowPatch::Resize {
                key: i * 701,
                height: 25.,
            }],
        )
        .unwrap();
    }
    let stats = s.row_stats(h).unwrap();
    assert!(
        stats.compactions >= 4 && stats.index_payload_bytes < 500000,
        "{stats:?}"
    );
    for i in [0, 1, 255, 256, 512, 999, 1099] {
        let key = i * 701;
        s.scroll_to_key(h, key, ListAlign::Start).unwrap();
        s.render().unwrap();
        assert_eq!(s.scroll_range(h).unwrap().0, (key * 24 + i) as f64);
        assert!(s.keyed_row(h, key).is_some());
    }
    s.scroll_to_key(h, 999999, ListAlign::End).unwrap();
    s.render().unwrap();
    assert_eq!(s.keyed_visible_range(h), Some(999990..1000000));
}
#[test]
fn staged_sort_filter_splice() {
    let (mut s, h) = viewport();
    s.keyed_range(h, 0, 1000, 24., |_, _, _| Ok(())).unwrap();
    s.render().unwrap();
    let anchor = s.keyed_row(h, 0).unwrap();
    s.edit_keyed_range(h, 0..100, |v| {
        v.reverse();
        v.retain(|x| x.0 % 2 == 0);
        v.insert(0, (2000, 24.))
    })
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.keyed_row(h, 0), Some(anchor));
    assert_eq!(s.keyed_visible_range(h), Some(50..60));
    for rows in [vec![(900, 24.)], vec![(1, 24.); 2], vec![(1, f32::NAN)]] {
        assert!(s.edit_keyed_range(h, 0..1, |v| *v = rows).is_err());
        assert_eq!(s.row_stats(h).unwrap().records, 951);
    }
    assert!(s.edit_keyed_range(h, 0..952, |_| panic!()).is_err());
    s.edit_keyed_range(h, 0..51, Vec::clear).unwrap();
    s.scroll_to_key(h, 100, ListAlign::Start).unwrap();
    s.render().unwrap();
    assert_eq!(s.keyed_visible_range(h), Some(0..10));
    assert!(s.keyed_row(h, 100).is_some());
}
#[test]
fn budgets_and_tails() {
    let (mut s, h) = viewport();
    s.keyed_range(h, 0, 1000, 24., |s, r, k| {
        s.append(
            r,
            Style::default(),
            Visual::Text(k.to_string(), 14., 400, Ink::Rgb(0)),
        )?;
        Ok(())
    })
    .unwrap();
    s.set_row_cache_limit(h, 12).unwrap();
    s.render().unwrap();
    let before = s.pixels().to_vec();
    s.scroll_to(h, 240.).unwrap();
    let stats = s.render().unwrap();
    let mut images = ImageCache::new(10000);
    let usage = s.resource_usage(&images, &stats);
    assert!(usage.parked > 0 && usage.text_entries > 0);
    s.set_row_cache_bytes(h, usage.parked / 2).unwrap();
    s.render().unwrap();
    assert_eq!(s.row_stats(h).unwrap().parked, 5);
    s.apply_resource_budget(
        &mut images,
        ResourceBudget {
            images: 0,
            software: 0,
            per_list: 0,
            text_entries: 0,
            #[cfg(any(
                all(feature = "webgl2", target_arch = "wasm32"),
                all(
                    feature = "gles",
                    any(windows, target_os = "macos", target_os = "linux")
                )
            ))]
            gpu: GpuBudget::default(),
        },
    )
    .unwrap();
    assert_eq!(s.resource_usage(&images, &stats).text_entries, 0);
    s.render().unwrap();
    assert_eq!(s.row_stats(h).unwrap().parked, 0);
    s.scroll_to(h, 0.).unwrap();
    s.render().unwrap();
    assert!(before == s.pixels());
    let mut w = FrameWindow::new(3).unwrap();
    assert_eq!(w.percentiles(), None);
    for i in [1000, 1, 5, 8] {
        w.push(Duration::from_nanos(i))
    }
    assert_eq!(w.percentiles(), Some([5, 8, 8, 8]));
}
#[test]
fn provider_cost() {
    for n in [100000, 1000000] {
        let (mut s, h) = viewport();
        let t = Instant::now();
        s.keyed_range(h, 0, n, 24., |_, _, _| Ok(())).unwrap();
        let install = t.elapsed();
        s.render().unwrap();
        let ready = t.elapsed();
        let mut times = FrameWindow::new(256).unwrap();
        for j in 0..256 {
            let i = if j % 8 == 0 { n - 1 } else { j };
            let t = Instant::now();
            s.scroll_to_key(h, i as u64, ListAlign::Start).unwrap();
            s.render().unwrap();
            times.push(t.elapsed());
            assert!(s.keyed_row(h, i as u64).is_some());
            assert_eq!(s.row_stats(h).unwrap().live, 10);
        }
        println!(
            "n={n} install={install:?} ready={ready:?} ns={:?} usage={:?}",
            times.percentiles(),
            s.row_stats(h)
        );
    }
}
