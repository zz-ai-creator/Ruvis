//! Render the documentation gallery with the software backend.
use ruvis::ui::{
    Canvas2D, Graphic, GridRange, Ink, Matrix, Scene, Vector, VirtualGrid, Visual,
    authoring::{
        Document, Format, Fragment, Group, GroupDrawing, OverlayRule, PenSample, Position, Region,
        pen_path,
    },
    canvas::{Brush, FillRule, Gradient, PathBuilder},
    taffy::prelude::*,
};
use std::{f32::consts::TAU, fs, path::PathBuf};

fn color(rgb: u32) -> [u8; 4] {
    (rgb << 8 | 255).to_be_bytes()
}
fn canvas(bg: u32) -> Canvas2D {
    let mut c = Canvas2D::new(880, 566).unwrap();
    c.state.fill = Brush::Solid(color(bg));
    c.fill_rect([0., 0., 880., 566.]);
    c
}
fn label(c: &mut Canvas2D, s: &str, x: f32, y: f32, size: f32, weight: u16, ink: u32) {
    c.state.font.size = size;
    c.state.font.weight = weight;
    c.state.fill = Brush::Solid(color(ink));
    c.fill_text(s, [x, y]);
}
fn dot(c: &mut Canvas2D, x: f32, y: f32, r: f32, col: u32) {
    c.state.fill = Brush::Solid(color(col));
    c.fill_path(
        &PathBuilder::from_circle(x, y, r).unwrap(),
        FillRule::Winding,
    );
}
fn ledger() -> Scene {
    let mut s = Scene::new(880, 566, 1.).unwrap();
    let mut head = Canvas2D::new(880, 82).unwrap();
    head.state.fill = Brush::Solid(color(0x18263d));
    head.fill_rect([0., 0., 880., 82.]);
    label(&mut head, "Market data", 26., 52., 32., 650, 0xffffff);
    label(
        &mut head,
        "1,000,000 rows    /    100 columns",
        523.,
        49.,
        20.,
        500,
        0xb9d8ed,
    );
    let mut panel = |y, h, visual| {
        s.append(
            s.root(),
            Style {
                position: ruvis::ui::taffy::Position::Absolute,
                inset: Rect {
                    top: length(y),
                    left: length(0.),
                    right: auto(),
                    bottom: auto(),
                },
                size: Size {
                    width: length(880.),
                    height: length(h),
                },
                ..Default::default()
            },
            visual,
        )
        .unwrap()
    };
    panel(0., 82., Visual::Picture(head.finish()));
    let v = panel(82., 484., Visual::Empty);
    let mut g = VirtualGrid::new(1_000_000, 100, 44., 149.).unwrap();
    g.axes[1].resize(0, 135.).unwrap();
    g.headers = [1, 1];
    g.frozen = [1, 1];
    g.scrollbars = true;
    g.style.background = Ink::Rgb(0xffffff);
    g.style.text = Ink::Rgb(0x233652);
    g.style.header = Ink::Rgb(0xe8eff8);
    g.style.line = Ink::Rgb(0xd4dfec);
    g.style.selection = Ink::Rgb(0x9de7d7);
    g.style.font_size = 18.;
    s.virtual_grid(v, "Market data", g, |[r, c]| {
        if r == 0 {
            return ["Record", "Asset", "Open", "High", "Low", "Close"]
                .get(c)
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Metric {c}"));
        }
        let base = 50. + (r * 71 % 41077) as f64 / 100.;
        match c {
            0 => format!("{r}"),
            1 => format!("AX-{:03}", r * 13 % 997),
            2 => format!("{base:.2}"),
            3 => format!("{:.2}", base + 3.15),
            4 => format!("{:.2}", base - 1.23),
            _ => format!("{:.2}", base + (r * c % 105) as f64 / 100.),
        }
    })
    .unwrap();
    s.render().unwrap();
    s.scroll_xy(v, 0., 44. * 724310.).unwrap();
    s.select_grid(
        v,
        Some(GridRange {
            start: [724313, 2],
            end: [724316, 4],
        }),
    )
    .unwrap();
    s.render().unwrap();
    s
}
fn waves() -> Canvas2D {
    let mut c = canvas(0x0b1029);
    for i in 0..=12 {
        c.state.fill = Brush::Solid(color(0x1c2540));
        c.fill_rect([i as f32 * 74., 0., 1., 566.]);
    }
    for i in 0..8 {
        c.fill_rect([0., i as f32 * 74., 880., 1.]);
    }
    for (phase, palette) in [
        (0., [0x3588fd, 0x6453ee, 0xff65bd]),
        (2.8, [0x0ce3ad, 0x4cedfc, 0x8d52f6]),
    ] {
        let mut gradient = Gradient::linear([0., 0.], [880., 0.]);
        for (i, col) in palette.into_iter().enumerate() {
            gradient.add_stop(i as f32 * 0.5, color(col)).unwrap()
        }
        c.state.stroke = Brush::Gradient(gradient);
        c.state.line.width = 1.65;
        for j in 0..42 {
            let k = j as f32 / 41.;
            c.state.alpha = 0.38 + 0.62 * k;
            c.begin_path();
            for i in 0..=220 {
                let x = i as f32 * 4.;
                let a = x / 880. * TAU;
                let y = 305.
                    + (a * 1.3 + phase + 1.4 * k).sin() * 125.
                    + (a * 2. + phase - k * 2.2).cos() * 64.
                    + (k - 0.5) * 108.;
                if i == 0 {
                    c.move_to(x, y)
                } else {
                    c.line_to(x, y)
                }
            }
            c.stroke();
        }
    }
    c.state.alpha = 1.;
    label(&mut c, "Waveforms", 32., 56., 32., 600, 0xffffff);
    dot(&mut c, 695., 46., 6., 0x53edf3);
    label(&mut c, "A", 710., 53., 20., 500, 0xffffff);
    dot(&mut c, 782., 46., 6., 0xef63cb);
    label(&mut c, "B", 797., 53., 20., 500, 0xffffff);
    c
}
fn shape(points: &[[f32; 2]], ink: u32) -> Graphic {
    let mut b = PathBuilder::new();
    b.move_to(points[0][0], points[0][1]);
    for p in &points[1..] {
        b.line_to(p[0], p[1])
    }
    b.close();
    Graphic::new(
        Vector::path(
            b.finish().unwrap(),
            Some((Ink::Rgb(ink), FillRule::Winding)),
            None,
        )
        .unwrap(),
    )
}
fn stack() -> Canvas2D {
    let mut c = canvas(0xeef2fe);
    for j in 0..19 {
        for i in 0..30 {
            dot(
                &mut c,
                10. + 30. * i as f32,
                12. + 30. * j as f32,
                1.4,
                0xc7d0ed,
            )
        }
    }
    let mut model = Group::default();
    for (i, (top, side, edge)) in [
        (0x26396a, 0x17244a, 0x405589),
        (0x5179ef, 0x254cd5, 0x365be7),
        (0x6ee6d6, 0x16aeaa, 0x3acbc1),
    ]
    .into_iter()
    .enumerate()
    {
        let mut plane = Group::default();
        let id = i as u64 * 100;
        let mut add = |n, pts: &[[f32; 2]], col| {
            let mut g = shape(pts, col);
            g.z = id as i32 + n;
            plane.insert(id + n as u64, g)
        };
        add(
            0,
            &[[-242., 0.], [0., 110.], [0., 135.], [-242., 25.]],
            edge,
        );
        add(1, &[[242., 0.], [0., 110.], [0., 135.], [242., 25.]], side);
        add(2, &[[-242., 0.], [0., -110.], [242., 0.], [0., 110.]], top);
        if i == 2 {
            for j in 0..5 {
                for k in 0..5 {
                    let x = (j - k) as f32 * 42.;
                    let y = (j + k - 4) as f32 * 19.;
                    add(
                        3 + j * 5 + k,
                        &[[x - 36., y], [x, y - 16.], [x + 36., y], [x, y + 16.]],
                        if (j + k) % 3 == 0 { 0x32beaf } else { 0xc1fff0 },
                    );
                }
            }
        }
        model
            .include(
                plane
                    .placed(Matrix::from_translate(440., 392. - 115. * i as f32), &[])
                    .unwrap(),
            )
            .unwrap();
    }
    let mut view = GroupDrawing::default();
    view.sync(&model).unwrap();
    let img = view
        .drawing()
        .export([0., 0., 880., 566.], 1., 0)
        .unwrap()
        .into_image();
    c.draw_image_at(&img, [0., 0.]).unwrap();
    for (i, s) in ["Tiles", "Paths", "Base"].iter().enumerate() {
        let y = 166. + 115. * i as f32;
        let x = if i == 1 { 190. } else { 690. };
        dot(&mut c, x, y, 5., 0x203467);
        label(
            &mut c,
            s,
            if i == 1 { 102. } else { 710. },
            y + 8.,
            23.,
            600,
            0x203467,
        )
    }
    c
}

fn document() -> Canvas2D {
    let mut c = canvas(0xfaf6ed);
    label(
        &mut c,
        "FIELD NOTES     /     VOL. 04",
        58.,
        61.,
        18.,
        700,
        0x9d4829,
    );
    label(&mut c, "12", 791., 61., 18., 600, 0x9d4829);
    c.fill_rect([58., 84., 764., 2.]);
    let title = "The shape of sound";
    let body = "A wave carries energy through a medium. Its frequency determines pitch, and its amplitude affects how loud it sounds.";
    let mut d = Document::new(&format!("{title}\n{body}"));
    let style = |size, weight, color| Format {
        size,
        weight,
        color,
        ..Format::default()
    };
    d.format(
        Position(0, 0)..Position(0, title.len()),
        style(62., 700, 0x1d3735ff),
    )
    .unwrap();
    d.format(
        Position(1, 0)..Position(1, body.len()),
        style(29., 400, 0x324140ff),
    )
    .unwrap();
    let start = body.find("frequency").unwrap();
    d.format(
        Position(1, start)..Position(1, start + 9),
        style(29., 700, 0xb63c13ff),
    )
    .unwrap();
    d.object(Position(1, 2), 1, [35., 27.]).unwrap();
    d.layout(0..2, 765.).unwrap();
    for (i, y) in [104., 212.].into_iter().enumerate() {
        c.save();
        c.translate(58., y);
        d.fragments(i, |part| match part {
            Fragment::Glyph(path, Ink::Rgba(rgba)) => {
                c.state.fill = Brush::Solid(rgba.to_be_bytes());
                c.fill_path(&path, FillRule::Winding);
            }
            Fragment::Object(b) => {
                for j in 0..5 {
                    let h = [8., 16., 25., 16., 8.][j];
                    c.state.fill = Brush::Solid(color(0xb63c13));
                    c.fill_rect([b.x + j as f32 * 6., b.y + 14. - h / 2., 3., h]);
                }
            }
            _ => {}
        })
        .unwrap();
        c.restore();
    }
    c.state.fill = Brush::Solid(color(0xe0e9dc));
    c.fill_rect([58., 381., 764., 132.]);
    for i in 0..123 {
        let a = i as f32 / 122.;
        let h = 4. + (a * TAU * 3.).sin().abs() * (a * TAU * 10.).cos().abs() * 47.;
        c.state.fill = Brush::Solid(color(if i < 42 { 0xb63c13 } else { 0x26625d }));
        c.fill_rect([72. + i as f32 * 6., 447. - h, 3., 2. * h]);
    }
    c
}
fn studio() -> Canvas2D {
    let mut c = canvas(0xffecdb);
    let circle = |x, y, r| Region::from_path(&PathBuilder::from_circle(x, y, r).unwrap()).unwrap();
    let a = circle(232., 248., 142.);
    let b = circle(341., 248., 142.);
    for (op, col) in [
        (OverlayRule::Union, 0xf76548),
        (OverlayRule::Intersect, 0xab2851),
    ] {
        c.state.fill = Brush::Solid(color(col));
        c.fill_path(
            &a.combine(&b, op).unwrap().path().unwrap(),
            FillRule::EvenOdd,
        );
    }
    let ring = circle(609., 248., 133.)
        .combine(&circle(609., 248., 87.), OverlayRule::Difference)
        .unwrap();
    c.state.fill = Brush::Solid(color(0xefa823));
    c.fill_path(&ring.path().unwrap(), FillRule::EvenOdd);
    for (j, col) in [0x252148, 0x317978].into_iter().enumerate() {
        let samples = (0..=180)
            .map(|i| {
                let t = i as f32 / 180.;
                let a = t * TAU;
                PenSample {
                    point: [
                        40. + 800. * t,
                        325. + j as f32 * 58. + (a * 1.45 + 0.8).sin() * 83. - t * 124.,
                    ],
                    pressure: 0.05 + 0.95 * (t * TAU * 0.5).sin().powi(2),
                    tilt: [30. * a.cos(), 20.],
                }
            })
            .collect::<Vec<_>>();
        let path = pen_path(&samples, if j == 0 { 47. } else { 18. }, 0.48).unwrap();
        c.state.fill = Brush::Solid(color(col));
        c.fill_path(&path, FillRule::Winding);
    }
    label(&mut c, "Shape studies", 46., 515., 34., 700, 0x252148);
    for (i, col) in [0xf76548, 0xab2851, 0xefa823, 0x252148, 0x317978]
        .into_iter()
        .enumerate()
    {
        dot(&mut c, 640. + i as f32 * 43., 502., 15., col)
    }
    c
}
fn main() {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("supply an output directory"),
    );
    fs::create_dir_all(&out).unwrap();
    ledger().save(out.join("grid.png")).unwrap();
    for (name, draw) in [
        ("canvas", waves as fn() -> Canvas2D),
        ("drawing", stack),
        ("document", document),
        ("pen", studio),
    ] {
        fs::write(out.join(format!("{name}.png")), draw().png().unwrap()).unwrap();
    }
}
