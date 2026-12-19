//! Browser command bridge for the offscreen verification suite.
fn main() {}
#[cfg(target_arch = "wasm32")]
mod web {
    use ruvis::ui::{canvas::*, taffy::prelude::*, *};
    struct Host {
        scene: Scene,
        leaf: Handle,
        canvas: Canvas2D,
        #[cfg(feature = "webgl2")]
        gpu: WebGlRenderer,
    }
    thread_local! {static HOST:std::cell::RefCell<Option<Host>>=const{std::cell::RefCell::new(None)};}
    thread_local! {static FONT:std::cell::RefCell<Vec<u8>>=const{std::cell::RefCell::new(Vec::new())};}
    #[unsafe(no_mangle)]
    pub extern "C" fn font_buffer(len: usize) -> *mut u8 {
        FONT.with_borrow_mut(|v| {
            v.resize(len, 0);
            v.as_mut_ptr()
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn start() {
        let mut scene = Scene::new(96, 64, 1.).unwrap();
        let leaf = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(96.),
                        height: length(64.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let mut canvas = if cfg!(feature = "webgl2") {
            Canvas2D::accelerated(96, 64)
        } else {
            Canvas2D::new(96, 64)
        }
        .unwrap();
        canvas.register_font("Inter Variable", FONT.take()).unwrap();
        HOST.set(Some(Host {
            scene,
            leaf,
            canvas,
            #[cfg(feature = "webgl2")]
            gpu: WebGlRenderer::new().unwrap(),
        }));
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn command(op: u32, x: f32, y: f32, w: f32, h: f32) {
        HOST.with_borrow_mut(|host| {
            let c = &mut host.as_mut().unwrap().canvas;
            match op {
                0 => c.reset(),
                1 => c.state.fill = Brush::Solid([x as u8, y as u8, w as u8, h as u8]),
                2 => c.fill_rect([x, y, w, h]),
                3 => c.clear_rect([x, y, w, h]),
                4 => c.save(),
                5 => c.restore(),
                6 => c.translate(x, y),
                7 => c.rotate(x),
                8 => c.rect([x, y, w, h]),
                9 => c.clip(FillRule::EvenOdd),
                10 => {
                    use BlendMode::*;
                    c.state.composite = [
                        SourceOver,
                        SourceIn,
                        SourceOut,
                        SourceAtop,
                        DestinationOver,
                        DestinationIn,
                        DestinationOut,
                        DestinationAtop,
                        Plus,
                        Source,
                        Xor,
                        Multiply,
                        Screen,
                        Overlay,
                        Darken,
                        Lighten,
                        ColorDodge,
                        ColorBurn,
                        HardLight,
                        SoftLight,
                        Difference,
                        Exclusion,
                        Hue,
                        Saturation,
                        Color,
                        Luminosity,
                    ][x as usize]
                }
                11 => {
                    let mut g = match x as u32 {
                        0 => Gradient::linear([0., 0.], [64., 0.]),
                        1 => Gradient::radial([32., 32.], 0., [32., 32.], 32.).unwrap(),
                        _ => Gradient::conic([32., 32.], 0.),
                    };
                    g.add_stop(0., [255, 0, 0, 255]).unwrap();
                    g.add_stop(1., [0, 0, 255, 255]).unwrap();
                    c.state.fill = Brush::Gradient(g)
                }
                12 => c.state.alpha = x,
                13 => c.arc([x, y], w, 0., std::f32::consts::TAU, false).unwrap(),
                14 => c.fill(FillRule::EvenOdd),
                15 => {
                    c.set_line_dash(&[6., 4.], 0.).unwrap();
                    c.line_to(x, y);
                    c.stroke()
                }
                16 => c.move_to(x, y),
                17 => c.quadratic_curve_to([x, y], [w, h]),
                18 => {
                    let mut tile = Canvas2D::new(2, 2).unwrap();
                    tile.put_image_data(
                        [0, 0],
                        [2, 2],
                        &[
                            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
                        ],
                    )
                    .unwrap();
                    c.state.smoothing = false;
                    if x == 0. {
                        c.draw_image(&tile.finish(), None, [8., 8., 48., 48.])
                            .unwrap()
                    } else {
                        c.state.fill =
                            Brush::Pattern(tile.finish(), Repeat::Both, Matrix::identity())
                    }
                }
                19 => {
                    c.state.filters = vec![match x as u32 {
                        0 => filters::invert(1.),
                        1 => filters::grayscale(1.),
                        2 => filters::sepia(1.),
                        3 => filters::contrast(0.5),
                        4 => filters::brightness(0.5),
                        5 => filters::saturate(2.),
                        6 => filters::opacity(0.5),
                        7 => filters::hue_rotate(std::f32::consts::FRAC_PI_2),
                        _ => Effect::Blur(1.),
                    }]
                }
                20 => c.state.shadow = Some(([8., 4.], x, Ink::Rgb(0x123456))),
                21 => {
                    c.state.font.families = vec!["Inter Variable".into()];
                    c.state.font.size = 18.;
                    assert!(c.measure_text("Ruvis").width > 0.);
                    c.fill_text("Ruvis", [6., 24.]);
                    c.stroke_text("Ruvis", [6., 50.])
                }
                22 => c.put_image_data([3, 5], [1, 1], &[255, 0, 0, 255]).unwrap(),
                _ => unreachable!(),
            }
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn frame() -> usize {
        HOST.with_borrow_mut(|host| {
            let a = host.as_mut().unwrap();
            a.canvas.sync(&mut a.scene, a.leaf).unwrap();
            #[cfg(feature = "webgl2")]
            {
                a.gpu.render(&mut a.scene).unwrap().gpu_paths
            }
            #[cfg(not(feature = "webgl2"))]
            {
                a.scene.render().unwrap();
                a.scene.pixels().as_ptr() as usize
            }
        })
    }
}
