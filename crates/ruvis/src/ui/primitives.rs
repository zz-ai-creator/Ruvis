//! Shared path packets. A standalone vector never allocates an object list.
//! Only viewport tiles and recorded canvases use the ordered packet variant.
pub(super) mod analytic;
pub(super) mod batch;
pub(super) use analytic::Boundary;
pub(super) mod effects;
pub(super) mod images;
use super::vector::Shape;
use super::*;
use crate::ui::graphics as sk;
pub use effects::Effect;
#[derive(Default, Clone)]
pub(super) struct Packet(pub Vec<(Vector, Matrix)>);
pub(super) struct RasterLayer {
    #[allow(dead_code)]
    pub id: u64,
    pub pixels: Pixmap,
}
pub(super) enum Segment {
    Paths(Vector, f32, [i32; 4], Matrix, Option<Rect>),
    Layer(Arc<RasterLayer>, i32, i32, f32),
}
pub(super) enum Geometry {
    Mixed(Vec<Segment>),
    Path(Vec<Shape>),
    Packet(Packet),
    Canvas(batch::Program),
}
impl Packet {
    pub fn visual(self) -> Visual {
        Visual::Vector(Vector(Arc::new(Geometry::Packet(self))))
    }
    pub fn paint(&self, dst: &mut Pixmap, accent: u32) {
        for (v, m) in &self.0 {
            v.paint_at(dst, *m, accent);
        }
    }
}
pub(super) fn stroke_path(
    path: sk::Path,
    style: &resources::Stroke,
    scale: f32,
) -> Option<sk::Path> {
    skia_cpu::stroke_outline(&path, style, scale)
}

impl Shape {
    pub(super) fn device_boundary(&self, m: Matrix) -> Option<Boundary> {
        if let Some((center, radius)) = self.circle {
            return Boundary::circle(m, center, radius);
        }
        if self.path.len() > 5 {
            return None;
        }
        if let Some(triangle) = Boundary::triangle(&self.path, m) {
            return Some(triangle);
        }
        Boundary::mapped(&self.path, m)
    }
}

impl Vector {
    pub(super) fn instances(&self) -> impl Iterator<Item = (&Shape, Matrix)> {
        let parts = match self.0.as_ref() {
            Geometry::Packet(packet) => packet.0.as_slice(),
            _ => &[],
        };
        self.shapes().iter().map(|s| (s, Matrix::identity())).chain(
            parts
                .iter()
                .flat_map(|(v, m)| v.shapes().iter().map(move |s| (s, *m))),
        )
    }
    pub(super) fn paint_at(&self, target: &mut Pixmap, view: Matrix, accent: u32) {
        skia_cpu::vector_tile(target, self, view, accent);
    }
}
