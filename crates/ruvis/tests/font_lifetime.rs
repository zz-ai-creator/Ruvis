#![cfg(all(windows, feature = "ui-core"))]

use ruvis::ui::{Ink, Scene, Visual};
use skia_safe::graphics;

// The strike counters are process-wide. Keep this test in its own executable.
#[test]
fn repeated_scenes_reuse_system_font_strikes() {
    let render = || {
        let mut scene = Scene::new(240, 96, 1.).unwrap();
        for (label, size, weight) in [("A", 11., 600), ("Batch edit", 14., 400)] {
            scene
                .append(
                    scene.root(),
                    Default::default(),
                    Visual::Text(label.into(), size, weight, Ink::Rgb(0)),
                )
                .unwrap();
        }
        assert!(!scene.render().unwrap().skia_fallback);
        scene.pixels().to_vec()
    };
    let expected = render();
    assert!(expected.iter().any(|&v| v != 0xffffff));
    let warm = graphics::font_cache_count_used();
    assert!(warm > 0);
    for _ in 1..80 {
        assert!(render() == expected);
    }
    assert_eq!(graphics::font_cache_count_used(), warm);
}
