//! Shared asymmetric raster fixture for desktop and browser backend checks.
use ruvis::Rect;

const W: usize = 160;
const H: usize = 96;
const BOXES: [[u32; 5]; 3] = [
    [0, 0, 160, 96, 0x123456],
    [7, 11, 73, 48, 0xd25031],
    [49, 37, 152, 85, 0x24ad80],
];

fn bounds(i: usize) -> [i32; 4] {
    let [l, t, r, b, _] = BOXES[i];
    Rect::new(l as _, t as _, r as _, b as _).unwrap().edges()
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub fn command(i: usize, field: usize) -> u32 {
    if field == 4 {
        BOXES[i][4]
    } else {
        bounds(i)[field] as u32
    }
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub fn pixel(x: i32, y: i32) -> u32 {
    for i in (0..BOXES.len()).rev() {
        let [l, t, r, b] = bounds(i);
        if (l..r).contains(&x) && (t..b).contains(&y) {
            return BOXES[i][4];
        }
    }
    0
}

#[cfg(feature = "ui")]
fn main() {
    use ruvis::ui::{taffy::prelude::*, *};
    let mut scene = Scene::new(W as _, H as _, 1.).unwrap();
    for i in 0..BOXES.len() {
        let [l, t, r, b] = bounds(i).map(|x| x as f32);
        scene
            .append(
                scene.root(),
                Style {
                    position: Position::Absolute,
                    inset: Rect {
                        left: length(l),
                        top: length(t),
                        right: auto(),
                        bottom: auto(),
                    },
                    size: Size {
                        width: length(r - l),
                        height: length(b - t),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(command(i, 4)), 0.),
            )
            .unwrap();
    }
    #[cfg(feature = "desktop")]
    if std::env::args().any(|arg| arg == "--window") {
        #[cfg(feature = "gles")]
        {
            scene.prefer_angle(true);
            scene.set_angle_readback(true);
        }
        let mut presented = false;
        ruvis::desktop::run_with_frame_at_scale(
            "Ruvis probe",
            scene,
            1.,
            |_, _| {},
            |_| {},
            |scene, _stats, wake| {
                #[cfg(feature = "gles")]
                println!(
                    "window renderer={}",
                    _stats
                        .gpu_renderer
                        .as_deref()
                        .expect("unexpected software fallback")
                );
                #[cfg(not(feature = "gles"))]
                println!("window renderer=Ruvis software");
                verify(scene);
                presented = true;
                wake.close();
            },
        )
        .unwrap();
        assert!(presented);
        return;
    }
    #[cfg(feature = "gles")]
    {
        let stats = scene.render_angle().expect("strict ANGLE render");
        println!("renderer={}", stats.gpu_renderer.expect("missing renderer"));
    }
    #[cfg(not(feature = "gles"))]
    {
        scene.render().unwrap();
        println!("renderer=Ruvis software");
    }
    verify(&scene);
}
#[cfg(feature = "ui")]
fn verify(scene: &ruvis::ui::Scene) {
    assert_eq!(scene.pixels().len(), W * H);
    for (i, p) in scene.pixels().iter().enumerate() {
        assert_eq!(
            *p & 0xffffff,
            pixel((i % W) as _, (i / W) as _),
            "pixel {i}"
        );
    }
    println!("verified {} RGB pixels", W * H);
}
#[cfg(not(feature = "ui"))]
fn main() {
    assert_eq!(pixel(W as i32 - 1, H as i32 - 1), BOXES[0][4]);
}
