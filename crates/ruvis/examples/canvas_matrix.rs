//! Browser command bridge for the offscreen verification suite.
fn main() {}
#[cfg(target_arch = "wasm32")]
mod web {
    use ruvis::ui::drawing::{Paint, PaintSource};
    use ruvis::ui::{canvas::*, taffy::prelude::*, *};
    fn gradient(x: f32) -> Brush {
        let mut g = match x as u32 {
            0 => Gradient::linear([0., 0.], [64., 0.]),
            1 => Gradient::radial([32., 32.], 0., [32., 32.], 32.).unwrap(),
            _ => Gradient::conic([32., 32.], 0.),
        };
        g.set_dither(true);
        g.add_stop(0., [255, 0, 0, 255]).unwrap();
        g.add_stop(1., [0, 0, 255, 255]).unwrap();
        Brush::Gradient(g)
    }
    fn tile() -> Image {
        Image::from_rgba8(
            2,
            2,
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
            ],
        )
        .unwrap()
    }
    fn blend(x: f32) -> BlendMode {
        use BlendMode::*;
        [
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
    fn filter(x: f32, y: f32) -> Effect {
        match x as u32 {
            0 => filters::css::invert(1.),
            1 => filters::grayscale(1.),
            2 => filters::sepia(1.),
            3 => filters::css::contrast(0.5),
            4 => filters::css::brightness(0.5),
            5 => filters::saturate(2.),
            6 => filters::css::opacity(0.5),
            7 => filters::hue_rotate(std::f32::consts::FRAC_PI_2),
            8 => Effect::GaussianBlur(1.),
            _ => Effect::GaussianBlur(y),
        }
    }
    #[derive(Default)]
    struct Retained {
        drawing: Drawing,
        state: State,
        clips: Vec<(Path, FillRule)>,
        stack: Vec<(State, usize)>,
        path: PathBuilder,
        circle: Option<[f32; 4]>,
        next: u64,
        end: [f32; 2],
    }
    impl Retained {
        fn insert(&mut self, p: Paint) {
            self.next += 1;
            self.drawing.set_paint(self.next, p).unwrap();
        }
        fn paint(&mut self, source: PaintSource) {
            self.insert(Paint {
                source,
                state: self.state.clone(),
                clips: self.clips.clone(),
                z: 0,
            });
        }
        fn add(&mut self, vector: Vector) {
            let mut graphic = Graphic::new(vector);
            graphic.transform = self.state.transform;
            graphic.opacity = self.state.alpha;
            graphic.blend = self.state.composite;
            graphic.effects.clone_from(&self.state.filters);
            if let Some((offset, blur, ink)) = self.state.shadow {
                graphic.effects.push(Effect::Shadow(offset, blur, ink));
            }
            graphic.clips.clone_from(&self.clips);
            self.next += 1;
            self.drawing.set(self.next, graphic).unwrap();
        }
        fn command(&mut self, op: u32, x: f32, y: f32, w: f32, h: f32) {
            let rect = |p: &mut PathBuilder| {
                p.move_to(x, y);
                p.line_to(x + w, y);
                p.line_to(x + w, y + h);
                p.line_to(x, y + h);
                p.close();
            };
            match op {
                1 => self.state.fill = Brush::Solid([x as u8, y as u8, w as u8, h as u8]),
                2 => {
                    let mut p = PathBuilder::new();
                    rect(&mut p);
                    let path = p.finish().unwrap();
                    if let Brush::Solid(color) = self.state.fill
                        && self.state.composite == BlendMode::SourceOver
                        && self.clips.is_empty()
                    {
                        let ink = Ink::Rgba(u32::from_be_bytes(color));
                        self.add(Vector::path(path, Some((ink, FillRule::Winding)), None).unwrap());
                    } else {
                        self.paint(PaintSource::Fill(path, FillRule::Winding));
                    }
                }
                3 => self.paint(PaintSource::Clear([x, y, w, h])),
                4 => self.stack.push((self.state.clone(), self.clips.len())),
                5 => {
                    let (state, len) = self.stack.pop().unwrap();
                    self.state = state;
                    self.clips.truncate(len);
                }
                6 => {
                    self.state.transform = self
                        .state
                        .transform
                        .pre_concat(Matrix::from_translate(x, y))
                }
                7 => {
                    self.state.transform = self
                        .state
                        .transform
                        .pre_concat(Matrix::from_rotate(x.to_degrees()))
                }
                8 => rect(&mut self.path),
                9 => self
                    .clips
                    .push((self.path.clone().finish().unwrap(), FillRule::EvenOdd)),
                10 => self.state.composite = blend(x),
                11 => self.state.fill = gradient(x),
                12 => self.state.alpha = x,
                13 => self.circle = Some([x - w, y - w, 2. * w, 2. * w]),
                14 => {
                    let Brush::Solid(rgba) = self.state.fill else {
                        unreachable!()
                    };
                    let ink = Ink::Rgba(u32::from_be_bytes(rgba));
                    let v = if let Some(bounds) = self.circle {
                        Vector::ellipse(bounds, Some(ink), None)
                    } else {
                        Vector::path(
                            self.path.clone().finish().unwrap(),
                            Some((ink, FillRule::EvenOdd)),
                            None,
                        )
                    };
                    self.add(v.unwrap());
                }
                15 => {
                    self.path.line_to(x, y);
                    let mut style = self.state.line.clone();
                    style.dash = StrokeDash::new(vec![6., 4.], 0.);
                    self.add(
                        Vector::path(
                            self.path.clone().finish().unwrap(),
                            None,
                            Some((Ink::Rgb(0), style)),
                        )
                        .unwrap(),
                    );
                }
                25 => self.path.line_to(x, y),
                26 => self.path.close(),
                27 => self.state.transform = self.state.transform.pre_scale(x, y),
                28 => self.path.cubic_to(x, y, w, h, self.end[0], self.end[1]),
                29 => self.end = [x, y],
                16 => self.path.move_to(x, y),
                17 => self.path.quad_to(x, y, w, h),
                18 => {
                    self.state.smoothing = false;
                    if x == 0. {
                        self.paint(PaintSource::Image(tile(), None, [8., 8., 48., 48.]));
                    } else {
                        self.state.fill = Brush::Pattern(tile(), Repeat::Both, Matrix::identity())
                    }
                }
                21 => {
                    self.state.text_masks = x == 1.;
                    self.state.font.families = vec!["Inter Variable".into()];
                    self.state.font.size = 18.;
                    for (baseline, stroke) in [(24., false), (50., true)] {
                        self.paint(PaintSource::Text("Ruvis".into(), [6., baseline], stroke));
                    }
                }
                22 => self.insert(Paint::pixels([3, 5], [1, 1], &[255, 0, 0, 255]).unwrap()),
                23 => {
                    self.state.text_masks = true;
                    self.state.font.families = vec!["Inter Variable".into()];
                    self.state.font.size = y;
                    self.paint(PaintSource::Text(
                        char::from_u32(x as u32).unwrap().to_string(),
                        [w, h],
                        false,
                    ));
                }
                19 => self.state.filters = vec![filter(x, y)],
                20 => self.state.shadow = Some(([8., 4.], x, Ink::Rgb(0x123456))),
                _ => unreachable!(),
            }
        }
    }
    #[cfg(feature = "webgl2")]
    thread_local! {static SOURCES:std::cell::Cell<[usize;4]>=const{std::cell::Cell::new([0;4])};}
    #[cfg(feature = "webgl2")]
    #[unsafe(no_mangle)]
    pub extern "C" fn source_count(index: usize) -> usize {
        SOURCES.get()[index]
    }
    struct Host {
        size: [u32; 2],
        end: [f32; 2],
        scale: f32,
        #[cfg(not(feature = "webgl2"))]
        rgba: bool,
        #[cfg(not(feature = "webgl2"))]
        export: Option<drawing::Export>,
        retained: Option<Retained>,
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
        configure(96, 64, 1., false)
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn configure(width: u32, height: u32, scale: f32, rgba: bool) {
        let w = (width as f32 * scale).round() as u32;
        let h = (height as f32 * scale).round() as u32;
        let mut scene = Scene::new(w, h, scale).unwrap();
        let leaf = scene
            .append(
                scene.root(),
                Style {
                    size: Size {
                        width: length(width as f32),
                        height: length(height as f32),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let mut canvas = if cfg!(feature = "webgl2") {
            Canvas2D::accelerated(w, h)
        } else {
            Canvas2D::new(w, h)
        }
        .unwrap();
        canvas
            .register_font("Inter Variable", FONT.with_borrow(Clone::clone))
            .unwrap();
        HOST.set(Some(Host {
            size: [width, height],
            scale,
            end: [0.; 2],
            #[cfg(not(feature = "webgl2"))]
            rgba,
            #[cfg(not(feature = "webgl2"))]
            export: None,
            retained: None,
            scene,
            leaf,
            canvas,
            #[cfg(feature = "webgl2")]
            gpu: {
                let mut gpu = WebGlRenderer::new().unwrap();
                gpu.set_transparent(rgba);
                gpu
            },
        }));
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn text_width() -> f32 {
        HOST.with_borrow_mut(|host| {
            let host = host.as_mut().unwrap();
            if let Some(d) = &host.retained {
                d.drawing
                    .measure_text(&d.state.font, "Ruvis")
                    .unwrap()
                    .width
            } else {
                host.canvas.measure_text("Ruvis").width
            }
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn command(op: u32, x: f32, y: f32, w: f32, h: f32) {
        HOST.with_borrow_mut(|host| {
            let host = host.as_mut().unwrap();
            if op == 24 {
                let mut next = Retained::default();
                if let Some(mut previous) = host.retained.take() {
                    previous.drawing.detach(&mut host.scene).unwrap();
                    for id in 1..=previous.next {
                        previous.drawing.remove(id);
                    }
                    next.drawing = previous.drawing;
                } else {
                    next.drawing
                        .register_font("Inter Variable", FONT.take())
                        .unwrap();
                }
                host.retained = Some(next);
                return;
            }
            if let Some(d) = &mut host.retained {
                return d.command(op, x, y, w, h);
            }
            let c = &mut host.canvas;
            match op {
                0 => {
                    c.reset();
                    c.scale(host.scale, host.scale);
                }
                1 => c.state.fill = Brush::Solid([x as u8, y as u8, w as u8, h as u8]),
                2 => c.fill_rect([x, y, w, h]),
                3 => c.clear_rect([x, y, w, h]),
                4 => c.save(),
                5 => c.restore(),
                6 => c.translate(x, y),
                7 => c.rotate(x),
                8 => c.rect([x, y, w, h]),
                9 => c.clip(FillRule::EvenOdd),
                10 => c.state.composite = blend(x),
                11 => c.state.fill = gradient(x),
                12 => c.state.alpha = x,
                13 => c.arc([x, y], w, 0., std::f32::consts::TAU, false).unwrap(),
                14 => c.fill(FillRule::EvenOdd),
                15 => {
                    c.set_line_dash(&[6., 4.], 0.).unwrap();
                    c.line_to(x, y);
                    c.stroke()
                }
                25 => c.line_to(x, y),
                26 => c.close_path(),
                27 => c.scale(x, y),
                28 => c.bezier_curve_to([x, y], [w, h], host.end),
                29 => host.end = [x, y],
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
                19 => c.state.filters = vec![filter(x, y)],
                20 => {
                    c.state.shadow = Some((
                        [8. * host.scale, 4. * host.scale],
                        x * host.scale,
                        Ink::Rgb(0x123456),
                    ))
                }
                21 => {
                    // Omitted JavaScript float arguments arrive as NaN.
                    c.state.text_masks = x == 1.;
                    c.state.font.families = vec!["Inter Variable".into()];
                    c.state.font.size = 18.;
                    assert!(c.measure_text("Ruvis").width > 0.);
                    c.fill_text("Ruvis", [6., 24.]);
                    c.stroke_text("Ruvis", [6., 50.])
                }
                23 => {
                    c.state.text_masks = true;
                    c.state.font.families = vec!["Inter Variable".into()];
                    c.state.font.size = y;
                    let glyph = char::from_u32(x as u32).unwrap();
                    c.fill_text(glyph.encode_utf8(&mut [0; 4]), [w, h]);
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
            #[cfg(not(feature = "webgl2"))]
            if a.rgba {
                if let Some(d) = &a.retained {
                    let [w, h] = a.size;
                    let export = a.export.insert(
                        d.drawing
                            .export([0., 0., w as f32, h as f32], a.scale, 0)
                            .unwrap(),
                    );
                    return export.pixels().as_ptr() as usize;
                }
                return a.canvas.premultiplied_pixels().as_ptr() as usize;
            }
            if let Some(d) = &mut a.retained {
                let _frame = d
                    .drawing
                    .sync_paths(&mut a.scene, a.leaf, a.size, Camera::default())
                    .unwrap();
                #[cfg(feature = "webgl2")]
                SOURCES.set([
                    _frame.image_ops,
                    _frame.glyph_runs,
                    _frame.bitmap_tiles,
                    _frame.frame.tiles,
                ]);
            } else {
                a.canvas.sync(&mut a.scene, a.leaf).unwrap();
            }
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
