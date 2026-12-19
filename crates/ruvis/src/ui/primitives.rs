//! Shared path packets. A standalone vector never allocates an object list.
//! Only viewport tiles and recorded canvases use the ordered packet variant.
pub(super) mod effects;
pub(super) mod images;
pub(super) mod tables;
use super::vector::Shape;
use super::*;
pub use effects::Effect;
pub(super) use effects::apply;
use resvg::tiny_skia as sk;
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
    Canvas(canvas::program::Program),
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
        for (shape, m) in self.instances() {
            let color = paint::solid(shape.ink, accent);
            let mut p = sk::Paint::default();
            p.set_color_rgba8(
                (color >> 16) as u8,
                (color >> 8) as u8,
                color as u8,
                paint::alpha(shape.ink),
            );
            target.fill_path(&shape.path, &p, shape.rule, view.pre_concat(m), None);
        }
    }
}
