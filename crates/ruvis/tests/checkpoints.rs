#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::time::Instant;

/// Uses the previous public API so the same probe runs on a pre-checkpoint engine.
#[test]
#[ignore = "release comparison with the previous engine"]
fn dispersed_resizes() {
    for n in [100000, 1000000] {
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
        let items: Vec<_> = (0..n).map(|i| (i, 24.)).collect();
        s.keyed_list(h, &items, |_, _, _| Ok(())).unwrap();
        drop(items);
        s.render().unwrap();
        let mut peak = 0;
        let mut times = Vec::new();
        for i in 0..1100 {
            let key = i * (n / 1200) + 10;
            let t = Instant::now();
            s.patch_keyed(h, &[RowPatch::Resize { key, height: 25. }])
                .unwrap();
            s.render().unwrap();
            times.push(t.elapsed().as_nanos());
            let r = s.row_stats(h).unwrap();
            peak = peak.max(r.index_payload_bytes);
            assert_eq!(r.live, 10);
        }
        for i in [0, 256, 511, 768, 1099] {
            let key = i * (n / 1200) + 10;
            s.scroll_to_key(h, key, ListAlign::Start).unwrap();
            s.render().unwrap();
            assert_eq!(s.scroll_range(h).unwrap().0, (key * 24 + i) as f64);
            assert!(s.keyed_row(h, key).is_some());
        }
        times.sort_unstable();
        let r = s.row_stats(h).unwrap();
        assert!(r.compactions > 0);
        println!(
            "records={n} p50={} p99={} max={} sum={} peak={} compactions={}",
            times[549],
            times[1088],
            times[1099],
            times.iter().sum::<u128>(),
            peak,
            r.compactions
        );
    }
}
