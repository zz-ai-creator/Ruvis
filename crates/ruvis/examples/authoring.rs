//! Export a shaped title, inline emblem and pressure stroke through Drawing.
use ruvis::ui::{
    Graphic, Ink, Matrix, Vector,
    authoring::*,
    resources::{FillRule, PathBuilder},
};
use std::{fs, path::PathBuf};
fn main() {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("supply an output directory"),
    );
    let mut doc = Document::new("Ruvis   Studio");
    doc.format(
        Position(0, 0)..Position(0, 5),
        Format {
            size: 32.,
            weight: 700,
            color: 0x144181ff,
            ..Format::default()
        },
    )
    .unwrap();
    doc.object(Position(0, 6), 11, [20., 20.]).unwrap();
    doc.layout(0..1, 300.).unwrap();
    let mut group = Group::default();
    let mut id = 0;
    let mut add = |path, ink| {
        let vector = Vector::path(path, Some((ink, FillRule::Winding)), None).unwrap();
        group.insert(id, Graphic::new(vector));
        id += 1;
    };
    doc.fragments(0, |fragment| match fragment {
        Fragment::Glyph(path, ink) => add(path, ink),
        Fragment::Object(b) => add(
            PathBuilder::from_circle(b.x + 10., b.y + 10., 9.).unwrap(),
            Ink::Rgb(0xe05824),
        ),
    })
    .unwrap();
    let pen = |x, y, pressure| PenSample {
        point: [x, y],
        pressure,
        tilt: [20., 5.],
    };
    let samples = [
        pen(2., 53., 0.25),
        pen(80., 49., 1.),
        pen(158., 54., 0.45),
        pen(230., 50., 0.1),
    ];
    add(pen_path(&samples, 6., 0.2).unwrap(), Ink::Rgb(0x148075));
    let mut view = GroupDrawing::default();
    view.sync(&group.placed(Matrix::from_translate(14., 10.), &[]).unwrap())
        .unwrap();
    let image = view.drawing().export([0., 0., 256., 80.], 3., 0).unwrap();
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("page.png"), image.png().unwrap()).unwrap();
    fs::write(dir.join("page.svg"), image.svg().unwrap()).unwrap();
    fs::write(dir.join("page.pdf"), image.pdf(216.).unwrap()).unwrap();
}
