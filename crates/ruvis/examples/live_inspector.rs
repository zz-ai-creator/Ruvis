//! An opt-in desktop scene. Pass the private credential to ruvis-inspector --stdin via stdin.
use ruvis::{
    desktop,
    ui::{ImageCache, Ink, Role, Scene, Visual, taffy::prelude::*},
};

fn block(width: f32, height: f32) -> Style {
    Style {
        size: Size {
            width: length(width),
            height: length(height),
        },
        flex_shrink: 0.,
        ..Default::default()
    }
}

fn main() {
    let mut scene = Scene::new(560, 320, 1.).unwrap();
    #[cfg(feature = "skia-gpu")]
    if std::env::args().any(|a| a == "--skia-gpu") {
        scene.prefer_skia_gpu(true);
    }
    let root = scene.root();
    let page = scene
        .append(
            root,
            Style {
                flex_direction: FlexDirection::Column,
                padding: Rect {
                    left: length(24.),
                    top: length(24.),
                    right: length(24.),
                    bottom: length(24.),
                },
                gap: Size {
                    width: length(12.),
                    height: length(12.),
                },
                ..block(560., 320.)
            },
            Visual::Panel(Ink::Rgb(0xf2f6fb), 0.),
        )
        .unwrap();
    scene
        .append(
            page,
            block(460., 38.),
            Visual::Text(
                "Ruvis    /    Live Inspector".into(),
                22.,
                600,
                Ink::Rgb(0x18304c),
            ),
        )
        .unwrap();
    let button = scene
        .append(
            page,
            block(220., 56.),
            Visual::Panel(Ink::Rgb(0x1554b0), 6.),
        )
        .unwrap();
    scene.control(button, "Change color", Role::Button).unwrap();
    let label = scene
        .append(
            button,
            Style {
                margin: Rect {
                    left: length(22.),
                    top: length(16.),
                    right: length(0.),
                    bottom: length(0.),
                },
                ..block(174., 24.)
            },
            Visual::Text("Change color".into(), 16., 600, Ink::Rgb(0xffffff)),
        )
        .unwrap();
    scene.set_pointer_events(label, false).unwrap();
    let parent = scene
        .append(
            page,
            block(345., 86.),
            Visual::Panel(Ink::Rgb(0xd9e3f2), 0.),
        )
        .unwrap();
    scene
        .append(
            parent,
            block(395., 54.),
            Visual::Panel(Ink::Rgb(0x3a967e), 0.),
        )
        .unwrap();
    scene.append(page, block(0., 12.), Visual::Empty).unwrap();
    let hidden = scene.append(page, block(48., 12.), Visual::Empty).unwrap();
    scene.set_visibility(hidden, Some(false)).unwrap();
    let cache = ImageCache::new(1024);
    println!("{}", scene.start_inspector().unwrap());
    scene.set_inspector_images(Some(&cache));
    scene
        .set_inspector_source(button, Some(("demo/Probe", "Button", 1, 1)))
        .unwrap();
    if std::env::args().any(|a| a == "--capture") {
        scene.set_inspector_capture(true).unwrap();
    }
    if std::env::args().any(|a| a == "--edits") {
        scene.set_inspector_edits(true).unwrap();
    }
    let framework = std::env::args().any(|a| a == "--framework");
    let publish = move |scene: &mut Scene, changed: bool| {
        if framework {
            let id = scene.inspect_id(button).unwrap();
            scene.set_inspector_provider("demo",Some(serde_json::json!({
                "version":1,"capabilities":["components","elements","styles","computed","state","dependencies"],
                "components":[{"id":"probe","name":"LiveProbe","nativeNodes":[id],"state":{"changed":changed},"dependencies":["changed → button.background"]}],
                "elements":[{"id":"color","name":"Button","component":"probe","nativeNodes":[id],"styles":[{"radius":6}],"computed":{"background":if changed {"#7c399b"} else {"#1554b0"}}}]
            }))).unwrap();
        }
    };
    let mut changed = false;
    publish(&mut scene, changed);
    let activate = move |scene: &mut Scene, h| {
        if h == button {
            changed = !changed;
            let color = if changed { 0x7c399b } else { 0x1554b0 };
            scene
                .apply(vec![ruvis::ui::Change::Visual(
                    button,
                    Visual::Panel(Ink::Rgb(color), 6.),
                )])
                .unwrap();
            publish(scene, changed);
        }
    };
    let scale = std::env::args().find_map(|a| {
        a.strip_prefix("--scale=")
            .map(|value| value.parse::<f32>().unwrap())
    });
    if let Some(scale) = scale {
        desktop::run_with_frame_at_scale(
            "Ruvis Live Probe",
            scene,
            scale,
            activate,
            |_| {},
            |_, _, _| {},
        )
        .unwrap()
    } else {
        desktop::run_interactive("Ruvis Live Probe", scene, activate, |_, _, _| {}).unwrap()
    }
}
