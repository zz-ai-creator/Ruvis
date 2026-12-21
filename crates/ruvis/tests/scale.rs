#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::time::Instant;
#[test]
fn bounded_population() {
    for count in [1000usize, 10000, 100000, 1000000] {
        let items: Vec<_> = (0..count).map(|i| (i as u64, 24.)).collect();
        let mut scene = Scene::new(320, 240, 1.).unwrap();
        let h = scene
            .append(
                scene.root(),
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
        let start = Instant::now();
        scene.keyed_list(h, &items, |_, _, _| Ok(())).unwrap();
        let index = start.elapsed();
        scene.render().unwrap();
        let mut samples = Vec::new();
        for step in 0..256 {
            let i = if step % 8 == 0 { count - 1 } else { step };
            let t = Instant::now();
            scene.scroll_to_key(h, i as u64, ListAlign::Start).unwrap();
            scene.render().unwrap();
            samples.push(t.elapsed().as_nanos());
            assert!(scene.keyed_row(h, i as u64).is_some());
            let [mounted, removed] = scene.lifecycle_counts();
            assert_eq!(mounted - removed, 11); // viewport plus exactly ten row roots
        }
        samples.sort_unstable();
        println!(
            "rows={count} index_ns={} frame_ns p50={} p90={} p99={}",
            index.as_nanos(),
            samples[128],
            samples[230],
            samples[253]
        );
    }
}
