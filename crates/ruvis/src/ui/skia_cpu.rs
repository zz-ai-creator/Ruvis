//! Experimental CPU raster paths. The caller owns damage, layout and compositing.
use super::*;
#[cfg(all(windows, feature = "skia-renderer"))]
pub(in crate::ui) mod retained;
use skia_safe as sk;

fn rect(r: Rect) -> sk::Rect {
    let [l, t, r, b] = r.edges().map(|v| v as f32);
    sk::Rect::new(l, t, r, b)
}
fn color(ink: Ink, accent: u32) -> sk::Color {
    sk::Color::from((u32::from(paint::alpha(ink)) << 24) | paint::solid(ink, accent))
}
fn draw(pixels: &mut [u32], stride: usize, clip: Rect, f: impl FnOnce(&sk::Canvas)) -> bool {
    let info = sk::ImageInfo::new(
        (stride as i32, (pixels.len() / stride) as i32),
        sk::ColorType::BGRA8888,
        sk::AlphaType::Opaque,
        None,
    );
    let Some(mut surface) =
        sk::surfaces::wrap_pixels(&info, bytemuck::cast_slice_mut(pixels), stride * 4, None)
    else {
        return false;
    };
    let canvas = surface.canvas();
    canvas.clip_rect(rect(clip), None, false);
    f(canvas);
    true
}
#[allow(deprecated, clippy::too_many_arguments)]
pub(super) fn panel(
    pixels: &mut [u32],
    stride: usize,
    clip: Rect,
    bounds: Rect,
    ink: Ink,
    radius: f32,
    gradient: Option<GradientFill>,
    accent: u32,
) -> bool {
    let mut fill = sk::Paint::default();
    fill.set_anti_alias(radius > 0.)
        .set_color(color(ink, accent));
    let r = rect(bounds);
    if let Some(g) = gradient {
        let GradientFill::Linear(g) = g else {
            return false;
        };
        if paint::alpha(g.from) != 255 || paint::alpha(g.to) != 255 {
            return false;
        }
        let pt = |v: [f32; 2]| (r.left + v[0] * r.width(), r.top + v[1] * r.height());
        let colors = [color(g.from, accent), color(g.to, accent)];
        let Some(shader) = sk::gradient_shader::linear(
            (pt(g.start), pt(g.end)),
            &colors[..],
            None,
            sk::TileMode::Clamp,
            None,
            None,
        ) else {
            return false;
        };
        fill.set_color(sk::Color::WHITE).set_shader(shader);
    }
    draw(pixels, stride, clip, |canvas| {
        if radius > 0. {
            canvas.draw_round_rect(r, radius, radius, &fill);
        } else {
            canvas.draw_rect(r, &fill);
        }
    })
}

#[cfg(all(feature = "skia-glyphs", windows))]
#[allow(clippy::too_many_arguments)]
pub(super) fn label(
    pixels: &mut [u32],
    stride: usize,
    clip: Rect,
    n: &Node,
    fonts: &mut paint::Fonts,
    scale: f32,
    xy: [i32; 2],
    ink: Ink,
    accent: u32,
) -> bool {
    let mut ok = false;
    draw(pixels, stride, clip, |canvas| {
        ok = draw_label(canvas, n, fonts, scale, xy, ink, accent)
    }) && ok
}

#[cfg(all(feature = "skia-glyphs", windows))]
fn draw_label(
    canvas: &sk::Canvas,
    n: &Node,
    fonts: &mut paint::Fonts,
    scale: f32,
    xy: [i32; 2],
    ink: Ink,
    accent: u32,
) -> bool {
    let buf = n.label_buffer(fonts, scale, n.label_width(scale));
    let Some(sys) = fonts.system.as_ref() else {
        return false;
    };
    let offset = n.lcd_offset(scale);
    let mut runs: Vec<(usize, u32, Ink, Vec<u16>, Vec<sk::Point>)> = Vec::new();
    for line in paint::aligned_runs(&buf, scale) {
        let (x, y) = n.text_origin(line.line_i, scale, line.baseline);
        for glyph in &line.glyphs {
            let pos = glyph.physical((x + offset[0], (y + offset[1]).round()));
            let key = pos.cache_key;
            if let std::collections::hash_map::Entry::Vacant(slot) =
                fonts.sk_faces.entry(key.font_id)
            {
                struct SharedFace(parley::FontData);
                impl AsRef<[u8]> for SharedFace {
                    fn as_ref(&self) -> &[u8] {
                        self.0.data.data()
                    }
                }
                let face = &sys.faces[key.font_id].data;
                let Some(tf) = sk::FontMgr::new().new_from_data(
                    sk::Data::new_with_owner(SharedFace(face.clone())),
                    face.index,
                ) else {
                    return false;
                };
                slot.insert(tf);
            }
            if runs.last().is_none_or(|a| {
                (a.0, a.1, a.2) != (key.font_id, key.font_size_bits, glyph.ink.unwrap_or(ink))
            }) {
                runs.push((
                    key.font_id,
                    key.font_size_bits,
                    glyph.ink.unwrap_or(ink),
                    Vec::new(),
                    Vec::new(),
                ));
            }
            let row = runs.last_mut().unwrap();
            row.3.push(key.glyph_id);
            row.4.push(sk::Point::new(
                pos.x as f32 + f32::from(key.phase) * 0.25,
                pos.y as f32,
            ));
        }
    }
    let mut fill = sk::Paint::default();
    fill.set_color(color(ink, accent)).set_anti_alias(true);

    for (id, size, tint, ids, positions) in runs {
        fill.set_color(color(tint, accent));
        let mut font = sk::Font::from_typeface(fonts.sk_faces[&id].clone(), f32::from_bits(size));
        font.set_subpixel(true)
            .set_edging(sk::font::Edging::AntiAlias);
        canvas.draw_glyphs_at(
            &ids,
            &positions[..],
            (xy[0] as f32, xy[1] as f32),
            &font,
            &fill,
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shadow(
    pixels: &mut [u32],
    stride: usize,
    clip: Rect,
    bounds: Rect,
    radius: f32,
    sh: Shadow,
    scale: f32,
    accent: u32,
) -> bool {
    let Some(filter) = sk::MaskFilter::blur(sk::BlurStyle::Normal, sh.blur * scale * 0.5, None)
    else {
        return false;
    };
    let mut p = sk::Paint::default();
    p.set_color(color(sh.color, accent))
        .set_anti_alias(true)
        .set_mask_filter(filter);
    let mut r = rect(bounds);
    r.offset((sh.x * scale, sh.y * scale));
    draw(pixels, stride, clip, |c| {
        c.draw_round_rect(r, radius, radius, &p);
    })
}

pub(super) fn gaussian(pix: &mut tiny_skia::Pixmap, sigma: f32, clamp: bool) -> bool {
    let info = sk::ImageInfo::new(
        (pix.width() as i32, pix.height() as i32),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    let Some(filter) = sk::image_filters::blur(
        (sigma, sigma),
        if clamp {
            sk::TileMode::Clamp
        } else {
            sk::TileMode::Decal
        },
        None,
        None,
    ) else {
        return false;
    };
    let Some(image) =
        sk::images::raster_from_data(&info, sk::Data::new_copy(pix.data()), info.min_row_bytes())
    else {
        return false;
    };
    let Some(mut surface) = sk::surfaces::wrap_pixels(&info, pix.data_mut(), None, None) else {
        return false;
    };
    let mut paint = sk::Paint::default();
    paint
        .set_blend_mode(sk::BlendMode::Src)
        .set_image_filter(filter);
    surface.canvas().draw_image(image, (0., 0.), Some(&paint));
    true
}

// Share the path adapter across retained Scene pictures, Drawing tiles and
// immediate Canvas2D. All coordinates are mapped once in device space.
pub(super) fn device_path(
    src: &tiny_skia::Path,
    rule: tiny_skia::FillRule,
    matrix: tiny_skia::Transform,
) -> sk::Path {
    use tiny_skia::PathSegment::*;
    let mut path = sk::PathBuilder::new();
    if rule == tiny_skia::FillRule::EvenOdd {
        path.set_fill_type(sk::PathFillType::EvenOdd);
    }
    let point = |mut p: tiny_skia::Point| {
        matrix.map_point(&mut p);
        (p.x, p.y)
    };
    for seg in src.segments() {
        match seg {
            MoveTo(p) => path.move_to(point(p)),
            LineTo(p) => path.line_to(point(p)),
            QuadTo(p, q) => path.quad_to(point(p), point(q)),
            CubicTo(p, q, z) => path.cubic_to(point(p), point(q), point(z)),
            Close => path.close(),
        };
    }
    path.detach()
}
fn on_pixmap(dst: &mut tiny_skia::Pixmap, paint: impl FnOnce(&sk::Canvas)) -> bool {
    let info = sk::ImageInfo::new(
        (dst.width() as i32, dst.height() as i32),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    let Some(mut surface) =
        sk::surfaces::wrap_pixels(&info, dst.data_mut(), info.min_row_bytes(), None)
    else {
        return false;
    };
    paint(surface.canvas());
    true
}
pub(super) fn solid_path(
    dst: &mut tiny_skia::Pixmap,
    path: &tiny_skia::Path,
    rule: tiny_skia::FillRule,
    [r, g, b, a]: [u8; 4],
) -> bool {
    on_pixmap(dst, |c| {
        let mut paint = sk::Paint::default();
        paint
            .set_anti_alias(true)
            .set_color(sk::Color::from_argb(a, r, g, b));
        c.draw_path(
            &device_path(path, rule, tiny_skia::Transform::identity()),
            &paint,
        );
    })
}
pub(super) fn vector_tile(
    dst: &mut tiny_skia::Pixmap,
    v: &Vector,
    m: tiny_skia::Transform,
    accent: u32,
) -> bool {
    on_pixmap(dst, |c| {
        let mut brush = sk::Paint::default();
        brush.set_anti_alias(true);
        for (shape, local) in v.instances() {
            brush.set_color(color(shape.ink, accent));
            c.draw_path(
                &device_path(&shape.path, shape.rule, m.pre_concat(local)),
                &brush,
            );
        }
    })
}
