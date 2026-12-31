//! Resolve the document viewport once and retain Skia commands, never a mutable DOM.
use super::{Error, HashMap, SvgViewport};
use skia_safe::{
    self as sk,
    svg::{Dom, Length, LengthUnit},
};
use std::{borrow::Cow, fmt::Write, string::String, vec::Vec};

mod convex;

pub(super) struct VectorImage {
    pub size: [f32; 2],
    pub viewport: Option<SvgViewport>,
    pub web: bool,
    picture: sk::Picture,
    fill: Option<convex::Fill>,
}

impl VectorImage {
    pub(super) fn playback(&self, canvas: &sk::Canvas) {
        if self
            .fill
            .as_ref()
            .and_then(|fill| fill.draw(canvas, self.size, &self.picture))
            .is_none()
        {
            self.picture.playback(canvas);
        }
    }
}

struct Embedded {
    #[cfg(feature = "png")]
    pixels: std::cell::Cell<usize>,
    #[cfg(feature = "png")]
    encoded: std::cell::Cell<usize>,
}

impl sk::resources::ResourceProvider for Embedded {
    fn load(&self, _: &str, _: &str) -> Option<sk::Data> {
        None
    }
    #[cfg(feature = "png")]
    fn load_image_asset(
        &self,
        path: &str,
        name: &str,
        _: &str,
    ) -> Option<sk::resources::ImageAsset> {
        if !path.is_empty() {
            return None;
        }
        let payload = name.strip_prefix("data:image/png;base64,")?;
        if payload.is_empty() || payload.contains(',') {
            return None;
        }
        // Restrict Skia's base64 helper to this one in-memory resource type.
        // Bound work before decoding and verify the actual codec before
        // handing the bytes to Skia's generic image asset factory.
        self.encoded
            .set(self.encoded.get().checked_sub(payload.len())?);
        let local = sk::resources::LocalResourceProvider::new(sk::FontMgr::empty());
        let data = sk::resources::ResourceProvider::load(&local, path, name)?;
        let codec =
            sk::Codec::from_data_with_decoders(data.clone(), &[sk::codec::png_decoder::decoder()])?;
        let size = codec.dimensions();
        let area = usize::try_from(size.width)
            .ok()?
            .checked_mul(usize::try_from(size.height).ok()?)?;
        self.pixels.set(self.pixels.get().checked_sub(area)?);
        sk::resources::ImageAsset::from_data(data, None)
    }
    fn load_typeface(&self, _: &str, _: &str) -> Option<sk::Typeface> {
        None
    }
    fn font_mgr(&self) -> sk::FontMgr {
        sk::FontMgr::new()
    }
}

const MAX_NODES: u32 = 1_000_000;
const MAX_BYTES: usize = 256 << 20;

// Skia's SVG parser accepts rgba() but drops #RRGGBBAA. Keep alpha on the
// paint itself, so inherited paint and fill/stroke opacity remain independent.
fn paint_colors<'a>(xml: &roxmltree::Document<'a>) -> Result<Cow<'a, str>, Error> {
    let text = xml.input_text();
    let mut converted = String::new();
    let mut cursor = 0;
    let mut paint = |name: &str, value: &str| -> Result<(), Error> {
        let value = value.trim();
        if matches!(
            name,
            "fill" | "stroke" | "color" | "stop-color" | "flood-color" | "lighting-color"
        ) && let Some(hex) = value.strip_prefix('#')
            && hex.len() == 8
            && hex.as_bytes().iter().all(u8::is_ascii_hexdigit)
            && let Ok(rgba) = u32::from_str_radix(hex, 16)
        {
            let start = (value.as_ptr() as usize)
                .checked_sub(text.as_ptr() as usize)
                .ok_or(Error::Image)?;
            let [r, g, b, a] = rgba.to_be_bytes();
            converted.push_str(text.get(cursor..start).ok_or(Error::Image)?);
            write!(converted, "rgba({r},{g},{b},{})", f32::from(a) / 255.).unwrap();
            cursor = start + value.len();
            if converted.len() + text.get(cursor..).ok_or(Error::Image)?.len() > MAX_BYTES {
                return Err(Error::Image);
            }
        }
        Ok(())
    };
    let root = xml.root_element().tag_name().name().as_ptr();
    for node in xml.descendants() {
        if !matches!(
            node.tag_name().namespace(),
            None | Some("http://www.w3.org/2000/svg")
        ) {
            continue;
        }
        for attr in node.attributes() {
            // Only splice literal attribute slices from the document body.
            // Never edit a shared DTD entity, a reference, or text content.
            let roxmltree::StringStorage::Borrowed(raw) = attr.value_storage() else {
                continue;
            };
            if attr.namespace().is_some() || raw.as_ptr() < root || !raw.contains('#') {
                continue;
            }
            if attr.name() == "style" && !raw.contains(['"', '\'', '\\', '/']) {
                // Leave strings, escapes and comments to Skia. A local url()
                // can contain semicolons without starting a new declaration.
                let mut depth = 0usize;
                for part in raw.split(|ch| {
                    match ch {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    ch == ';' && depth == 0
                }) {
                    if let Some((name, value)) = part.split_once(':') {
                        paint(name.trim(), value)?;
                    }
                }
            } else {
                paint(attr.name(), raw)?;
            }
        }
    }
    if cursor == 0 {
        return Ok(Cow::Borrowed(text));
    }
    converted.push_str(&text[cursor..]);
    Ok(Cow::Owned(converted))
}

// The DOM normalizes missing dimensions to 100%. The distinction matters
// when only one side is specified. Check the expanded tree before recording
// so repeated local references cannot evade the document budgets.
fn prepare(text: &str) -> Result<([bool; 2], bool, Cow<'_, str>), Error> {
    let xml = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            nodes_limit: MAX_NODES + 1,
            ..Default::default()
        },
    )
    .map_err(|_| Error::Image)?;
    let root = xml.root_element();
    let tag = root.tag_name();
    if tag.name() != "svg" || !matches!(tag.namespace(), None | Some("http://www.w3.org/2000/svg"))
    {
        return Err(Error::Image);
    }
    let mut ids = HashMap::new();
    for node in xml.descendants() {
        if let Some(id) = node.attribute("id")
            && ids.insert(id, node).is_some()
        {
            // Budget validation and Skia must resolve the same target.
            return Err(Error::Image);
        }
    }
    let mut stack = Vec::new();
    stack.push((root, 0, false));
    let mut left = MAX_NODES;
    while let Some((node, depth, siblings)) = stack.pop() {
        if depth > 1024 || left == 0 {
            return Err(Error::Image);
        }
        left -= 1;
        if siblings && let Some(next) = node.next_sibling_element() {
            stack.push((next, depth, true));
        }
        if let Some(child) = node.first_element_child() {
            stack.push((child, depth + 1, true));
        }
        if node.has_tag_name("use") {
            // SVG 1.1 and SVG 2 spellings can coexist. Bound both targets,
            // independent of the native parser's attribute precedence.
            let href = node.attribute("href");
            let legacy = node.attribute(("http://www.w3.org/1999/xlink", "href"));
            for iri in href.into_iter().chain(legacy.filter(|l| Some(*l) != href)) {
                if let Some(target) = iri.trim().strip_prefix('#').and_then(|id| ids.get(id)) {
                    stack.push((*target, depth + 1, false));
                }
            }
        }
    }
    let specified = [root.has_attribute("width"), root.has_attribute("height")];
    Ok((specified, convex::simple(root), paint_colors(&xml)?))
}

// Intrinsic CSS pixels use 96 dpi. Skia's intrinsic_size() evaluates
// percentage lengths against an empty viewport, so resolve them explicitly.
fn length(length: &Length, reference: f32, em: f32) -> f32 {
    let n = length.value;
    match length.unit {
        LengthUnit::Number | LengthUnit::PX => n,
        LengthUnit::Percentage => reference * (n / 100.),
        LengthUnit::EMS => n * em,
        LengthUnit::EXS => n * em / 2.,
        LengthUnit::IN => n * 96.,
        LengthUnit::CM => n * 96. / 2.54,
        LengthUnit::MM => n * 96. / 25.4,
        LengthUnit::PT => n * 96. / 72.,
        LengthUnit::PC => n * 96. / 6.,
        LengthUnit::Unknown => f32::NAN,
    }
}

fn positive([w, h]: [f32; 2]) -> bool {
    w.is_finite() && w > 0. && h.is_finite() && h > 0.
}

// Intrinsic content uses the geometry bounds, excluding stroke and filters.
// Keep the full path until after transforms so rotated curves stay tight.
fn content_size(root: &sk::svg::Svg, [w, h]: [f32; 2], em: f32) -> Option<[f32; 2]> {
    use sk::svg::{Display, TypedNode as Node};
    let mut nodes = Vec::new();
    let mut extent = [0_f32; 2];
    fn enqueue(
        group: &sk::svg::Container,
        transform: sk::Matrix,
        em: f32,
        nodes: &mut Vec<(sk::svg::Node, sk::Matrix, f32)>,
    ) {
        nodes.extend(
            group
                .children()
                .iter()
                .cloned()
                .map(|node| (node, transform, em)),
        );
    }
    enqueue(root, *root.transform(), em, &mut nodes);
    while let Some((node, parent, em)) = nodes.pop() {
        if node.display() == Some(&Display::None) {
            continue;
        }
        let em = node
            .font_size()
            .and_then(|f| f.size())
            .map_or(em, |v| length(v, em, em));
        let x = |v: &Length| length(v, w, em);
        let y = |v: &Length| length(v, h, em);
        let (path, matrix) = match node.typed() {
            Node::G(g) => {
                enqueue(
                    &g,
                    sk::Matrix::concat(&parent, g.transform()),
                    em,
                    &mut nodes,
                );
                continue;
            }
            Node::Rect(r) => {
                let rect = sk::Rect::from_xywh(x(r.x()), y(r.y()), x(r.width()), y(r.height()));
                if !positive([rect.width(), rect.height()]) {
                    continue;
                }
                let rx = r.rx().map(x);
                let ry = r.ry().map(y);
                let corners = sk::RRect::new_rect_xy(
                    rect,
                    rx.or(ry).unwrap_or_default().clamp(0., rect.width() * 0.5),
                    ry.or(rx).unwrap_or_default().clamp(0., rect.height() * 0.5),
                );
                (sk::Path::rrect(corners, None), *r.transform())
            }
            Node::Circle(c) => {
                let radius = length(c.r(), w.hypot(h) * core::f32::consts::FRAC_1_SQRT_2, em);
                (
                    sk::Path::circle((x(c.cx()), y(c.cy())), radius, None),
                    *c.transform(),
                )
            }
            Node::Ellipse(e) => {
                let (cx, cy) = (x(e.cx()), y(e.cy()));
                let rx = e.rx().or_else(|| e.ry()).map_or(0., x);
                let ry = e.ry().or_else(|| e.rx()).map_or(0., y);
                if !positive([rx, ry]) {
                    continue;
                }
                let oval = sk::Rect::new(cx - rx, cy - ry, cx + rx, cy + ry);
                (sk::Path::oval(oval, None), *e.transform())
            }
            Node::Line(l) => (
                sk::Path::line((x(l.x1()), y(l.y1())), (x(l.x2()), y(l.y2()))),
                *l.transform(),
            ),
            Node::Path(p) => (p.path().clone(), *p.transform()),
            Node::Polygon(p) | Node::Polyline(p) => (
                sk::Path::polygon(p.points(), false, None, None),
                *p.transform(),
            ),
            // Skia resolves local references and nested viewport contexts.
            Node::Use(_) | Node::Svg(_) | Node::Image(_) => return None,
            _ => continue,
        };
        if path.is_empty() {
            continue;
        }
        let transform = sk::Matrix::concat(&parent, &matrix);
        let bounds = path.try_make_transform(&transform)?.compute_tight_bounds();
        extent[0] = extent[0].max(bounds.right);
        extent[1] = extent[1].max(bounds.bottom);
    }
    Some(extent)
}

fn record(dom: &mut Dom, [w, h]: [f32; 2], measure: bool) -> Result<sk::Picture, Error> {
    dom.set_container_size((w, h));
    let mut recorder = sk::PictureRecorder::new();
    // A command recording does not allocate a bitmap. Keep overflow available
    // for object-fit and for measuring content beyond the initial viewport.
    let limit = 32_000_000.;
    let bounds = sk::Rect::new(-limit, -limit, limit, limit);
    dom.render(recorder.begin_recording(bounds, measure));
    recorder
        .finish_recording_as_picture(None)
        .ok_or(Error::Image)
}

pub(super) fn decode(data: &[u8], web: bool) -> Result<VectorImage, Error> {
    // Bound parser input separately from the expanded reference graph.
    if data.len() > MAX_BYTES {
        return Err(Error::Image);
    }
    let text = std::str::from_utf8(data).map_err(|_| Error::Image)?;
    let (specified, simple, text) = prepare(text)?;
    let provider = Embedded {
        #[cfg(feature = "png")]
        pixels: std::cell::Cell::new(32_000_000),
        #[cfg(feature = "png")]
        encoded: std::cell::Cell::new(192 << 20),
    };
    let mut dom = Dom::from_str(text, provider).map_err(|_| Error::Image)?;
    let root = dom.root();
    let viewport = SvgViewport::parse(&root);
    let view = root
        .view_box()
        .map(|r| [r.width(), r.height()])
        .filter(|&v| positive(v));
    let [vw, vh] = view.unwrap_or([100., 100.]);
    let em = root
        .font_size()
        .and_then(|f| f.size())
        .map_or(12., |value| length(value, 12., 12.));
    let width = root.width();
    let height = root.height();
    let mut size = [length(width, vw, em), length(height, vh, em)];
    if view.is_some() {
        match specified {
            [true, false] => size[1] = vh * size[0] / vw,
            [false, true] => size[0] = vw * size[1] / vh,
            _ => {}
        }
    }
    if !positive(size) {
        return Err(Error::Image);
    }
    let relative = [width, height]
        .iter()
        .any(|v| v.unit == LengthUnit::Percentage);
    if view.is_none() && relative {
        // Without a viewBox, relative dimensions first use the 100px
        // default viewport. Keep the origin so leading space is retained.
        let content = if let Some(size) = content_size(&root, size, em) {
            size
        } else {
            let bounds = record(&mut dom, [100., 100.], true)?.cull_rect();
            [bounds.right, bounds.bottom]
        };
        if positive(content) {
            size = content;
        }
    }
    let fill = if web && simple {
        convex::Fill::from_svg(&root, size, em)
    } else {
        None
    };
    let picture = record(&mut dom, size, false)?;
    Ok(VectorImage {
        size,
        viewport,
        web,
        picture,
        fill,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROUND: &str = r#"<path fill="red" d="M18 10A8 8 0 0 1 2 10A8 8 0 0 1 18 10Z"/>"#;
    const MIXED: &str = r#"<path fill="blue" d="M2 7 C2 5 3 4 5 4 H15 A3 3 0 0 1 18 7 V13 A3 3 0 0 1 15 16 H5 A3 3 0 0 1 2 13 Z"/>"#;

    fn sample(body: &str) -> VectorImage {
        let xml = std::format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20">{body}</svg>"#
        );
        decode(xml.as_bytes(), true).unwrap()
    }

    fn render(image: &VectorImage, size: i32, tiles: i32, direct: bool) -> Vec<u8> {
        let mut dst = sk::surfaces::raster_n32_premul((size, size)).unwrap();
        let c = dst.canvas();
        c.clear(sk::Color::TRANSPARENT);
        for i in 0..tiles {
            let save = c.save();
            c.clip_rect(
                sk::Rect::new(
                    (i * size / tiles) as f32,
                    0.,
                    ((i + 1) * size / tiles) as f32,
                    size as f32,
                ),
                None,
                false,
            );
            let scale = size as f32 / 20.;
            c.scale((scale, scale));
            if direct {
                image.picture.playback(c);
            } else {
                image.playback(c);
            }
            c.restore_to_count(save);
        }
        let info = sk::ImageInfo::new_n32_premul((size, size), None);
        let mut rgba = std::vec![0;size as usize * size as usize *4];
        assert!(dst.read_pixels(&info, &mut rgba, info.min_row_bytes(), (0, 0)));
        rgba
    }

    #[test]
    fn conic_fan_keeps_tangent_coverage_inside_the_chord() {
        let image = sample(r#"<path d="M20 10a10 10 0 1 1-20 0 10 10 0 0 1 20 0"/>"#);
        let pixels = render(&image, 40, 1, false);
        assert_eq!(pixels, render(&image, 40, 5, false));
        let alpha = |x: usize, y: usize| pixels[(40 * y + x) * 4 + 3];
        // The fan meets the viewport along the left tangent. The next
        // sample outside the chord still needs fractional curve coverage.
        assert_eq!(alpha(0, 17), 255);
        assert_eq!(alpha(39, 22), 255);
        assert_eq!(alpha(9, 3), 255);
        assert!(alpha(0, 16).abs_diff(176) <= 1);
    }

    #[test]
    fn conic_coverage_survives_partial_damage_and_resizing() {
        for body in [ROUND, MIXED] {
            let image = sample(body);
            assert!(image.fill.is_some());
            for size in [18, 25, 30, 36] {
                let full = render(&image, size, 1, false);
                assert_ne!(full, render(&image, size, 1, true));
                assert_eq!(full, render(&image, size, 4, false));
            }
        }
        let image = sample(ROUND);
        let full = render(&image, 18, 1, false);
        let alpha = |x: usize, y: usize| full[(18 * y + x) * 4 + 3];
        // Opposite octants share a single implicit boundary.
        assert_eq!(alpha(4, 3), alpha(13, 14));
        assert!(alpha(4, 3).abs_diff(151) <= 1);
        let mixed = sample(MIXED);
        let (full, dom) = (render(&mixed, 20, 1, false), render(&mixed, 20, 1, true));
        for y in 4..7 {
            let start = (y * 20 + 2) * 4;
            assert_eq!(full[start..start + 12], dom[start..start + 12]);
        }
    }

    #[test]
    fn rectangle_coverage_is_independent_of_inert_grouping_and_damage() {
        const BOX: &str = r#"<path fill="red" d="M2 2H18V18H2Z"/>"#;
        let baseline = render(&sample(BOX), 25, 1, false);
        assert!(baseline[(25 * 2 + 2) * 4 + 3].abs_diff(128) <= 1);
        for body in [
            std::format!("<g><g>{BOX}</g></g>"),
            r#"<polygon fill="red" points="2,2 2,18 18,18 18,2"/>"#.into(),
            r#"<rect fill="red" x="2" y="2" width="16" height="16"/>"#.into(),
        ] {
            let image = sample(&body);
            assert!(image.fill.is_some());
            assert_eq!(baseline, render(&image, 25, 7, false));
        }
        for body in [
            std::format!(r#"<g opacity=".5">{BOX}</g>"#),
            std::format!(r#"<g transform="translate(1 1)">{BOX}</g>"#),
            std::format!(r#"<g clip-path="none">{BOX}</g>"#),
            std::format!(r#"<g fill="blue">{BOX}</g>"#),
            std::format!("<g>{BOX}{BOX}</g>"),
            std::format!("<g>{BOX}</g>{BOX}"),
            r#"<rect width="16" height="16" rx="1"/>"#.into(),
            r#"<path d="M2 2L18 3V18H2Z"/>"#.into(),
        ] {
            let image = sample(&body);
            assert!(image.fill.is_none(), "{body}");
            assert_eq!(render(&image, 25, 1, false), render(&image, 25, 1, true));
        }
    }

    #[test]
    fn general_svg_compositing_and_nonconvex_paths_keep_dom() {
        for body in [
            std::format!("<g>{ROUND}</g>"),
            std::format!("{ROUND}{MIXED}"),
            ROUND.replace("red", "#80402080"),
            ROUND.replace("red", "none"),
            ROUND.replace("<path", r#"<path stroke="black""#),
            ROUND.replace("<path", r#"<path opacity="0.5""#),
            ROUND.replace("<path", r#"<path transform="translate(1 1)""#),
            ROUND.replace("Z", " M5 5H15V15H5Z"),
            std::string::String::from(r#"<path d="M2 10A8 8 0 0 1 18 10L10 6Z"/>"#),
        ] {
            let image = sample(&body);
            assert!(image.fill.is_none());
            assert_eq!(render(&image, 25, 1, false), render(&image, 25, 1, true));
        }
        let image = sample(ROUND);
        let mut surface = sk::surfaces::raster_n32_premul((40, 40)).unwrap();
        let canvas = surface.canvas();
        canvas.rotate(45., None);
        assert!(
            image
                .fill
                .as_ref()
                .unwrap()
                .draw(canvas, image.size, &image.picture)
                .is_none()
        );
    }

    #[test]
    fn conic_controls_outside_viewport_keep_unclipped_coverage() {
        // The arc stays inside the viewport, but its tangent intersections
        // extend beyond it. Compare with the same picture on a larger surface.
        for path in ["M14 14A6.5 6.5 0 1 1 15 13Z", "M6 6A6.5 6.5 0 1 1 5 7Z"] {
            let image = sample(&std::format!(r#"<path d="{path}"/>"#));
            let bounds = *sk::Path::from_svg(path).unwrap().bounds();
            for size in [16, 20, 24, 25, 30, 32, 40, 48] {
                let mut dst = sk::surfaces::raster_n32_premul((size + 32, size + 32)).unwrap();
                let c = dst.canvas();
                c.clear(sk::Color::TRANSPARENT);
                let scale = size as f32 / 20.;
                // Match the tile origin; changing integer translation can
                // itself change subdivision for nearly tangent curves.
                let dx = (-bounds.left * scale).max(0.).ceil();
                let dy = (-bounds.top * scale).max(0.).ceil();
                c.translate((dx, dy));
                c.scale((scale, scale));
                image.picture.playback(c);
                let info = sk::ImageInfo::new_n32_premul((size, size), None);
                let mut reference = std::vec![0; info.min_row_bytes() * size as usize];
                assert!(dst.read_pixels(
                    &info,
                    &mut reference,
                    info.min_row_bytes(),
                    (dx as i32, dy as i32)
                ));
                let full = render(&image, size, 1, false);
                let peak = full
                    .iter()
                    .zip(reference)
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap();
                assert!(peak == 0, "{path} at {size}: {peak}");
                assert_eq!(full, render(&image, size, 7, false));
            }
        }
        let outside = sample(r#"<path d="M-5 10A15 15 0 1 1 25 10Z"/>"#);
        assert!(outside.fill.is_none());
        assert_eq!(
            render(&outside, 24, 1, false),
            render(&outside, 24, 1, true)
        );
    }
}
