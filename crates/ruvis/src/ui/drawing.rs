//! Retained graphics in logical world coordinates. Each graphic is an isolated
//! group of vector parts with its own transform, clip stack and filter chain.
use super::*;
pub use sk::{BlendMode, Transform as Matrix};
use std::collections::{BTreeMap, BTreeSet};
use tiny_skia as sk;
mod effects;
mod paint_ops;
pub use paint_ops::{Paint, PaintSource};
mod spatial;
use spatial::{Box2, Index};
type P = [f32; 2];

fn map(m: Matrix, [x, y]: P) -> P {
    let mut p = sk::Point::from_xy(x, y);
    m.map_point(&mut p);
    [p.x, p.y]
}
fn finite(p: P) -> bool {
    p.into_iter().all(f32::is_finite)
}
fn valid(m: Matrix) -> bool {
    m.is_finite() && m.invert().is_some_and(|t| t.is_finite())
}
impl Scene {
    /// Set a full affine transform about the top-left corner in logical units.
    /// Replaces the center-based transform. Descendants inherit the mapping.
    pub fn set_matrix(&mut self, h: Handle, m: Matrix) -> Result<(), Error> {
        self.check(h)?;
        if !valid(m) {
            return Err(Error::Invalid);
        }
        let value = (!m.is_identity()).then_some(m);
        if self.nodes[&h.1].matrix != value || self.nodes[&h.1].affine != Affine::default() {
            self.invalidate_style(h);
            let n = self.nodes.get_mut(&h.1).unwrap();
            n.matrix = value;
            n.affine = Affine::default();
        }
        Ok(())
    }
    /// Map node-local logical points to logical scene coordinates using the
    /// last collected geometry. This projection is independent of hit clipping.
    pub fn local_to_world(&self, h: Handle, p: P) -> Option<P> {
        self.check(h).ok()?;
        let n = &self.nodes[&h.1];
        let [x, y, ..] = n.local?.edges();
        let out = map(
            n.world,
            [x as f32 + p[0] * self.scale, y as f32 + p[1] * self.scale],
        )
        .map(|a| a / self.scale);
        finite(out).then_some(out)
    }
    /// Invert the last collected local-to-world mapping, including ancestors.
    pub fn world_to_local(&self, h: Handle, p: P) -> Option<P> {
        self.check(h).ok()?;
        let n = &self.nodes[&h.1];
        let [x, y, ..] = n.local?.edges();
        let [a, b] = map(n.world.invert()?, p.map(|a| a * self.scale));
        let out = [(a - x as f32) / self.scale, (b - y as f32) / self.scale];
        finite(out).then_some(out)
    }
}
/// Uniform zoom and pan, independent of output pixel density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    zoom: f32,
    offset: P,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.,
            offset: [0.; 2],
        }
    }
}
impl Camera {
    /// Current magnification.
    pub fn zoom(self) -> f32 {
        self.zoom
    }
    /// World-to-view matrix for combining with a graphic transform.
    pub fn matrix(self) -> Matrix {
        Matrix::from_row(self.zoom, 0., 0., self.zoom, self.offset[0], self.offset[1])
    }
    /// Project a world coordinate into the viewport.
    pub fn project(self, p: P) -> P {
        map(self.matrix(), p)
    }
    /// Recover a world coordinate from a viewport position.
    pub fn unproject(self, p: P) -> P {
        [
            (p[0] - self.offset[0]) / self.zoom,
            (p[1] - self.offset[1]) / self.zoom,
        ]
    }
    /// Move the drawing by a logical viewport displacement.
    pub fn pan(&mut self, d: P) -> Result<(), Error> {
        let o = [self.offset[0] + d[0], self.offset[1] + d[1]];
        if !finite(o) {
            return Err(Error::Invalid);
        }
        self.offset = o;
        Ok(())
    }
    /// Set absolute zoom while preserving the world point under the anchor.
    pub fn zoom_at(&mut self, p: P, zoom: f32) -> Result<(), Error> {
        let w = self.unproject(p);
        let o = [p[0] - w[0] * zoom, p[1] - w[1] * zoom];
        if !(1. / 1024.0..=1024.).contains(&zoom) || !finite(o) {
            return Err(Error::Invalid);
        }
        self.offset = o;
        self.zoom = zoom;
        Ok(())
    }
}
pub use super::primitives::Effect;
/// One independently editable object. Parts paint in order into one transparent group.
#[derive(Clone, PartialEq)]
pub struct Graphic {
    /// Retained local geometry. Cloning shares the flattened paths.
    pub parts: Vec<Vector>,
    /// Local to world, including shear and reflection.
    pub transform: Matrix,
    /// Local clipping paths intersect in sequence after filtering.
    pub clips: Vec<(sk::Path, sk::FillRule)>,
    /// Ordered effects.
    pub effects: Vec<Effect>,
    /// Blends the finished group with lower objects.
    pub blend: BlendMode,
    /// Group opacity between zero and one.
    pub opacity: f32,
    /// Larger values draw later. Equal depths sort by numeric object ID.
    pub z: i32,
}
impl Graphic {
    /// A single part with identity transform and source-over composition.
    pub fn new(v: Vector) -> Self {
        Self {
            parts: std::vec![v],
            transform: Matrix::identity(),
            clips: Vec::new(),
            effects: Vec::new(),
            blend: BlendMode::SourceOver,
            opacity: 1.,
            z: 0,
        }
    }
    /// Transform a point to the graphic's coordinates.
    pub fn local_point(&self, p: P) -> Option<P> {
        let q = map(self.transform.invert()?, p);
        finite(q).then_some(q)
    }
    // Each shadow offset is snapped once. A chain can drift by half a
    // device pixel per step beyond its continuous support.
    fn fringe(&self) -> f32 {
        1. + self
            .effects
            .iter()
            .filter(|e| matches!(e, Effect::Shadow(..)))
            .count() as f32
            * 0.5
    }
    fn validate(&self) -> Result<(), Error> {
        use BlendMode::*;
        if !valid(self.transform)
            || !(0.0..=1.).contains(&self.opacity)
            || self.parts.is_empty()
            || self.clips.len() > 32
            || self.effects.len() > MAX_EFFECTS
            || !matches!(
                self.blend,
                SourceOver
                    | Multiply
                    | Screen
                    | Overlay
                    | Darken
                    | Lighten
                    | Difference
                    | Exclusion
                    | Plus
                    | HardLight
                    | SoftLight
                    | ColorBurn
                    | ColorDodge
                    | Hue
                    | Saturation
                    | Color
                    | Luminosity
            )
        {
            return Err(Error::Invalid);
        }
        for f in &self.effects {
            match f {
                Effect::ComponentTransfer(s, b)
                    if s.iter().chain(b).all(|x| x.is_finite()) && b[3] <= 0. => {}
                Effect::GaussianBlur(r) | Effect::Blur(r) if (0.0..=256.).contains(r) => {}
                Effect::Shadow(o, r, _)
                    if finite(*o)
                        && o.iter().all(|x| x.abs() <= 4096.)
                        && (0.0..=256.).contains(r) => {}
                Effect::ColorMatrix(m) if m.iter().all(|x| x.is_finite()) && m[19] <= 0. => {}
                _ => return Err(Error::Invalid),
            }
        }
        Ok(())
    }
}
struct Item {
    paint: Option<Box<Paint>>,
    g: Graphic,
    bounds: Box2,
    clips: Vec<Vector>,
}
impl Item {
    fn new(g: Graphic) -> Result<Self, Error> {
        g.validate()?;
        let clips = g
            .clips
            .iter()
            .map(|(p, r)| Vector::path(p.clone(), Some((Ink::Rgb(0), *r)), None))
            .collect::<Result<Vec<_>, _>>()?;
        let bounds = g.extent(&g.parts)?;
        Ok(Self {
            g,
            bounds,
            clips,
            paint: None,
        })
    }
}
/// Retained world with one optional scene attachment. Export is independent of that attachment.
#[derive(Default)]
pub struct Drawing {
    #[cfg(all(windows, feature = "skia-renderer"))]
    skia_renderer: bool,
    items: HashMap<u64, Item>,
    global: BTreeSet<u64>,
    fonts: std::sync::Mutex<paint_ops::FontCache>,
    index: Index,
    view: Option<View>,
}
struct View {
    direct: bool,
    parent: Handle,
    size: [u32; 2],
    scale: f32,
    camera: Camera,
    accent: u32,
    cache: effects::LayerCache,
    tiles: BTreeMap<[u32; 2], Handle>,
    dirty: BTreeSet<[u32; 2]>,
}
/// Counts from a single viewport synchronization.
#[derive(Default, Debug, Clone, Copy)]
pub struct DrawingFrame {
    /// Rebuilt tiles, including ones which became empty.
    pub tiles: usize,
    /// Number of graphic submissions summed over the rebuilt tiles.
    pub submissions: usize,
}
/// Submission decisions for dirty tiles. The scene chooses the actual renderer.
#[derive(Default, Debug)]
pub struct PathFrame {
    /// Updated tiles and submitted graphics.
    pub frame: DrawingFrame,
    /// Tiles queued as direct vector packets.
    pub vector_tiles: usize,
    /// Image and pattern operations, including cached text masks, in encoded batches.
    pub image_ops: usize,
    /// Vector glyph runs evaluated by the fragment shader in encoded batches.
    pub glyph_runs: usize,
    /// Tiles isolated into software images to preserve composition.
    pub bitmap_tiles: usize,
    /// Tiles with independently composited path and isolation segments.
    pub mixed_tiles: usize,
    /// Isolated graphic rasters reused across tiles or prior synchronizations.
    pub reused_layers: usize,
    /// Retained raster payload bytes for this viewport.
    pub cached_layer_bytes: usize,
}
impl Drawing {
    /// Create an empty world with Skia rasterization of supported vector tiles.
    #[cfg(all(windows, feature = "skia-renderer"))]
    pub fn new_skia() -> Self {
        Self {
            skia_renderer: true,
            ..Self::default()
        }
    }
    /// Create an empty world.
    pub fn new() -> Self {
        Self::default()
    }
    /// Retrieve a vector graphic. For paint operations use [Self::get_paint].
    pub fn get(&self, id: u64) -> Option<&Graphic> {
        self.items
            .get(&id)
            .filter(|i| i.paint.is_none())
            .map(|i| &i.g)
    }
    /// Insert or replace a graphic. Validation precedes any change to the index.
    pub fn set(&mut self, id: u64, g: Graphic) -> Result<(), Error> {
        if self.get(id) == Some(&g) {
            return Ok(());
        }
        let item = Item::new(g)?;
        self.remove(id);
        self.index.insert(id, item.bounds);
        self.damage(item.bounds, item.g.fringe());
        self.items.insert(id, item);
        Ok(())
    }
    /// Replace just one path, preserving shared geometry and damaging only the
    /// old and new part footprints including filter support.
    pub fn replace_part(&mut self, id: u64, index: usize, v: Vector) -> Result<(), Error> {
        let item = self.items.get_mut(&id).ok_or(Error::Invalid)?;
        if item.paint.is_some() {
            return Err(Error::Invalid);
        }
        let old = item.g.parts.get(index).ok_or(Error::Invalid)?;
        if *old == v {
            return Ok(());
        }
        let a = item.g.extent(std::slice::from_ref(old))?;
        let b = item.g.extent(std::slice::from_ref(&v))?;
        if let Some(view) = &mut self.view {
            view.cache.forget(id)
        }
        item.g.parts[index] = v;
        let bounds = item.g.extent(&item.g.parts)?;
        if bounds != item.bounds {
            self.index.remove(id, item.bounds);
            self.index.insert(id, bounds);
            item.bounds = bounds;
        }
        let fringe = item.g.fringe();
        self.damage(a, fringe);
        self.damage(b, fringe);
        Ok(())
    }
    /// Remove the item and invalidate its last extent.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(old) = self.items.remove(&id) else {
            return false;
        };
        if let Some(view) = &mut self.view {
            view.cache.forget(id)
        }
        if self.global.remove(&id) {
            self.damage_all();
        }
        self.index.remove(id, old.bounds);
        self.damage(old.bounds, old.g.fringe());
        true
    }
    fn damage(&mut self, b: Box2, fringe: f32) {
        if let Some(v) = &mut self.view {
            let [l, t, r, d] = b.mapped(v.camera.matrix()).expand(fringe / v.scale).0;
            v.mark([l, t, r, d]);
        }
    }
    /// Release the tile nodes from their scene. Geometry remains available for reuse.
    pub fn detach(&mut self, scene: &mut Scene) -> Result<(), Error> {
        if let Some(view) = &self.view {
            if view.parent.0 != scene.id {
                return Err(Error::Stale);
            }
            for &h in view.tiles.values() {
                if scene.check(h).is_ok() {
                    scene.remove(h)?
                }
            }
        }
        self.view = None;
        Ok(())
    }
    /// Synchronize an integer logical viewport into an empty, explicitly sized
    /// container. Reserve its children for the drawing. Call after camera, scale,
    /// accent or geometry changes and before rendering the scene.
    pub fn sync(
        &mut self,
        scene: &mut Scene,
        parent: Handle,
        size: [u32; 2],
        camera: Camera,
    ) -> Result<DrawingFrame, Error> {
        Ok(self.sync_impl(scene, parent, size, camera, false)?.frame)
    }
    /// Submit simple graphics as reusable paths to software, ANGLE or WebGL2.
    /// Retained paints use the shared bounded paint program. Unsupported batches
    /// and tiles mixing paints with isolated graphics can fall back to software.
    /// Source-over tiles may interleave paths with isolated layers. Destination-dependent
    /// blends and tiles beyond segmentation limits use the CPU tile rasterizer.
    pub fn sync_paths(
        &mut self,
        scene: &mut Scene,
        parent: Handle,
        size: [u32; 2],
        camera: Camera,
    ) -> Result<PathFrame, Error> {
        self.sync_impl(scene, parent, size, camera, true)
    }
    /// Resolve an empty, explicitly sized viewport and submit its dirty tiles.
    /// Use a clipped inner container without padding, borders or scrollbars.
    /// Hidden or fully clipped views retain their pending changes until visible.
    pub fn sync_viewport(
        &mut self,
        scene: &mut Scene,
        parent: Handle,
        camera: Camera,
    ) -> Result<Option<PathFrame>, Error> {
        scene.check(parent)?;
        if self.view.as_ref().is_some_and(|v| v.parent != parent)
            || scene.surfaces.contains_key(&parent)
            || scene.nodes[&parent.1].surface_base.is_some()
        {
            return Err(Error::Invalid);
        }
        #[cfg(all(feature = "texture-d3d11", windows))]
        if scene.textures.contains_key(&parent) {
            return Err(Error::Invalid);
        }
        scene.resolve_layout(&mut Stats::default())?;
        let Some([_, _, w, h]) = scene.layout_bounds(parent)? else {
            return Ok(None);
        };
        if w <= 0. || h <= 0. {
            return Ok(None);
        }
        let layout = scene.layout.layout(parent.1).map_err(|_| Error::Stale)?;
        if layout.padding != Default::default()
            || layout.border != Default::default()
            || layout.scrollbar_size != Default::default()
        {
            return Err(Error::Invalid);
        }
        self.sync_paths(scene, parent, [w.ceil() as u32, h.ceil() as u32], camera)
            .map(Some)
    }
    /// Map a logical scene point into the last synchronized drawing's world.
    /// Checks clipping, but leaves event routing and occlusion to the host.
    pub fn viewport_point(&self, scene: &Scene, point: [f32; 2]) -> Option<[f32; 2]> {
        let view = self.view.as_ref()?;
        scene.check(view.parent).ok()?;
        let [x, y] = point.map(|v| (v * scene.scale).floor() as i32);
        if !finite(point) || !scene.inside_clip(view.parent, x, y) {
            return None;
        }
        Some(
            view.camera
                .unproject(scene.world_to_local(view.parent, point)?),
        )
    }
    fn sync_impl(
        &mut self,
        scene: &mut Scene,
        parent: Handle,
        size: [u32; 2],
        camera: Camera,
        direct: bool,
    ) -> Result<PathFrame, Error> {
        scene.check(parent)?;
        let scale = scene.scale;
        let [w, h] = size;
        dimensions(w as f32, h as f32, scale)?;
        if w.div_ceil(TILE) as u64 * h.div_ceil(TILE) as u64 > 16384 {
            return Err(Error::Surface);
        }
        if let Some(v) = &self.view {
            if v.parent != parent {
                return Err(Error::Invalid);
            }
            if v.size != size || v.scale != scale {
                self.detach(scene)?
            }
        }
        if !valid(camera.matrix().post_scale(scale, scale)) {
            return Err(Error::Invalid);
        }
        if self.view.is_none() {
            if scene.child_order(parent)?.next().is_some()
                || scene.grid(parent).is_some()
                || scene.rows.contains_key(&parent)
                || scene.virtual_rows(parent).is_some()
            {
                return Err(Error::Invalid);
            }
            let mut v = View {
                direct,
                parent,
                size,
                scale,
                camera,
                accent: scene.accent,
                cache: Default::default(),
                tiles: Default::default(),
                dirty: Default::default(),
            };
            v.mark([0., 0., w as f32, h as f32]);
            self.view = Some(v);
        }
        let view = self.view.as_mut().unwrap();
        if view.camera != camera || view.accent != scene.accent || view.direct != direct {
            view.cache = Default::default();
            view.direct = direct;
            view.camera = camera;
            view.accent = scene.accent;
            view.mark([0., 0., w as f32, h as f32])
        }
        let mut cache = core::mem::take(&mut view.cache);
        #[cfg(all(windows, feature = "skia-renderer"))]
        {
            cache.skia_renderer = self.skia_renderer;
        }
        cache.hits = 0;
        let mut result = PathFrame::default();
        let frame = &mut result.frame;
        let pending: Vec<_> = view.dirty.iter().copied().collect();
        for key in pending {
            let [x, y] = key.map(|v| v * TILE);
            let width = TILE.min(w - x);
            let height = TILE.min(h - y);
            let px = |v: u32| (v as f32 * scale).round();
            let pixels = [
                (px(x + width) - px(x)).max(1.) as u32,
                (px(y + height) - px(y)).max(1.) as u32,
            ];
            let m = camera
                .matrix()
                .post_scale(scale, scale)
                .post_translate(-px(x), -px(y));
            let ids = self.tile_ids(m, pixels)?;
            let packet = if self.uses_paint_batch(&ids, m) {
                let tile = self.paint_tile(m, pixels, scene.accent, &ids, direct, &mut cache)?;
                let visual = tile.tile_visual(scale);
                if let Visual::Vector(v) = &visual
                    && let primitives::Geometry::Canvas(batch) = v.0.as_ref()
                {
                    let [images, runs] = batch.sources();
                    result.image_ops += images;
                    result.glyph_runs += runs;
                }
                Some((visual, ids.len()))
            } else if direct {
                if ids.iter().all(|id| {
                    let g = &self.items[id].g;
                    g.opacity == 1.
                        && g.blend == BlendMode::SourceOver
                        && g.effects.is_empty()
                        && g.clips.is_empty()
                }) {
                    let mut packet = primitives::Packet::default();
                    for id in &ids {
                        let g = &self.items[id].g;
                        let t = m.pre_concat(g.transform).post_scale(1. / scale, 1. / scale);
                        packet.0.extend(g.parts.iter().map(|v| (v.clone(), t)));
                    }
                    Some((packet.visual(), ids.len()))
                } else {
                    None
                }
            } else {
                None
            };
            let (visual, count) = if let Some(v) = packet {
                if matches!(v.0, Visual::Picture(_)) {
                    result.bitmap_tiles += 1;
                } else {
                    result.vector_tiles += 1;
                }
                v
            } else if direct
                && let Some(visual) =
                    self.segments(m, pixels, scale, scene.accent, &ids, &mut cache)?
            {
                result.mixed_tiles += 1;
                (visual, ids.len())
            } else {
                result.bitmap_tiles += 1;
                let (layer, count) = self.render_ids(m, pixels, scene.accent, &mut cache, &ids)?;
                (
                    Visual::Picture(Image(Arc::new(Source::Bitmap(layer)))),
                    count,
                )
            };
            let v = self.view.as_mut().unwrap();
            if let Some(&tile) = v.tiles.get(&key) {
                // Size and layout are fixed for the lifetime of a tile.
                scene.check(tile)?;
                scene.nodes.get_mut(&tile.1).unwrap().visual = visual;
                scene.invalidate_paint(tile);
                scene.record(Event::Visual(tile));
            } else {
                use taffy::prelude::{auto, length};
                let style = Style {
                    position: taffy::Position::Absolute,
                    inset: taffy::Rect {
                        left: length(x as f32),
                        top: length(y as f32),
                        right: auto(),
                        bottom: auto(),
                    },
                    size: Size {
                        width: length(width as f32),
                        height: length(height as f32),
                    },
                    ..Default::default()
                };
                let tile = scene.append(parent, style, visual)?;
                v.tiles.insert(key, tile);
            }
            v.dirty.remove(&key);
            frame.tiles += 1;
            frame.submissions += count;
        }
        result.reused_layers = cache.hits;
        result.cached_layer_bytes = cache.bytes;
        self.view.as_mut().unwrap().cache = cache;
        Ok(result)
    }
    /// Render a world-space rectangle [x, y, width, height] into a transparent
    /// bitmap, independent of the current camera. The scale is pixels per world unit.
    pub fn export(&self, region: [f32; 4], scale: f32, accent: u32) -> Result<Export, Error> {
        let [x, y, w, h] = region;
        Box2::region(region)?;
        let [width, height] = dimensions(w, h, scale)?;
        let mut cache = effects::LayerCache::default();
        #[cfg(all(windows, feature = "skia-renderer"))]
        {
            cache.skia_renderer = self.skia_renderer;
        }
        let mut result = Pixmap::new(width, height).ok_or(Error::Surface)?;
        for j in (0..height).step_by(256) {
            for i in (0..width).step_by(256) {
                let size = [256.min(width - i), 256.min(height - j)];
                let m = Matrix::from_row(
                    scale,
                    0.,
                    0.,
                    scale,
                    -x * scale - i as f32,
                    -y * scale - j as f32,
                );
                if !valid(m) {
                    return Err(Error::Invalid);
                }
                let (layer, _) = self.render_tile(m, size, accent, &mut cache)?;
                let row = size[0] as usize * 4;
                for (dy, src) in layer.data().chunks_exact(row).enumerate() {
                    let start = 4 * ((j as usize + dy) * width as usize + i as usize);
                    result.data_mut()[start..start + row].copy_from_slice(src);
                }
            }
        }
        Ok(Export(result))
    }
}
const MAX_EFFECTS: usize = 32;
const TILE: u32 = 128;
impl View {
    fn mark(&mut self, [l, t, r, b]: [f32; 4]) {
        let [w, h] = self.size;
        let start = |x: f32| (x / TILE as f32).floor() as u32;
        let end = |x: f32| (x / TILE as f32).ceil() as u32;
        for x in start(l)..end(r.min(w as f32)) {
            for y in start(t)..end(b.min(h as f32)) {
                self.dirty.insert([x, y]);
            }
        }
    }
}
fn dimensions(w: f32, h: f32, scale: f32) -> Result<[u32; 2], Error> {
    if !scale.is_finite() || scale <= 0. {
        return Err(Error::Invalid);
    }
    let size = [w, h].map(|v| (v * scale).ceil() as u32);
    if size.contains(&0) || u64::from(size[0]) * u64::from(size[1]) > 32_000_000 {
        return Err(Error::Surface);
    }
    Ok(size)
}
/// Transparent, premultiplied RGBA8 offscreen result.
pub struct Export(Pixmap);
impl Export {
    /// Physical output dimensions in pixels.
    pub fn size(&self) -> [u32; 2] {
        [self.0.width(), self.0.height()]
    }
    /// Packed premultiplied RGBA8, top row first.
    pub fn pixels(&self) -> &[u8] {
        self.0.data()
    }
    /// Encode a transparent PNG with straight alpha.
    pub fn png(&self) -> Result<Vec<u8>, Error> {
        canvas::Encoding::Png.encode(&self.0)
    }
    /// Encode the exported region, including explicit JPEG matte selection.
    pub fn encode(&self, format: canvas::Encoding) -> Result<Vec<u8>, Error> {
        format.encode(&self.0)
    }
    /// Reuse the pixels in a scene without encoding.
    pub fn into_image(self) -> Image {
        Image(Arc::new(Source::Bitmap(self.0)))
    }
}
