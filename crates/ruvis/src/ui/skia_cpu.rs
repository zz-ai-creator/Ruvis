//! Shared Skia recording and raster operations. Ruvis owns scheduling and damage.
use super::*;
mod chord;
pub(in crate::ui) mod contour;
mod extents;
pub(super) mod indicator;
pub(in crate::ui) mod retained;
mod strikes;
mod triangle;
pub(super) use extents::{effect_margin, logical_coverage};
#[cfg(test)]
mod tests;
use skia_safe as sk;
pub(super) use strikes::{CanvasGlyphs, GlyphRuns, glyph_path, outline_font};

fn rect(r: Rect) -> sk::Rect {
    let [l, t, r, b] = r.edges().map(|v| v as f32);
    sk::Rect::new(l, t, r, b)
}
pub(super) fn color(ink: Ink, accent: u32) -> sk::Color {
    sk::Color::from((u32::from(paint::alpha(ink)) << 24) | paint::solid(ink, accent))
}
fn draw(pixels: &mut [u32], stride: usize, clip: Rect, f: impl FnOnce(&sk::Canvas)) -> bool {
    let info = sk::ImageInfo::new(
        (stride as i32, (pixels.len() / stride) as i32),
        sk::ColorType::BGRA8888,
        sk::AlphaType::Opaque,
        None,
    );
    // Only this final, opaque framebuffer has a known display geometry.
    // Only layers with proven opaque text backings may preserve it.
    // Set the same Windows text transfer as the Ganesh target at creation.
    // A cached glyph strike must not depend on which frame requested it first.
    let props = if cfg!(windows) {
        sk::SurfaceProps::new_with_text_properties(
            Default::default(),
            sk::PixelGeometry::RGBH,
            sk::SurfaceProps::MAX_CONTRAST_INCLUSIVE,
            0.,
        )
    } else {
        sk::SurfaceProps::new(Default::default(), sk::PixelGeometry::Unknown)
    };
    let Some(mut surface) = sk::surfaces::wrap_pixels(
        &info,
        bytemuck::cast_slice_mut(pixels),
        stride * 4,
        Some(&props),
    ) else {
        return false;
    };
    let canvas = surface.canvas();
    canvas.clip_rect(rect(clip), None, false);
    f(canvas);
    true
}
fn label_lcd(_n: &Node) -> bool {
    #[cfg(windows)]
    {
        !_n.gray_foreground && _n.opacity == 1. && _n.text_shadows.is_none()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

// The rect blitter rounds its leading and trailing spans differently.
// Use Skia's closed contours for fractional coverage on either edge.
fn rect_contour(r: sk::Rect) -> sk::Path {
    sk::Path::polygon(
        &[
            (r.left, r.top),
            (r.right, r.top),
            (r.right, r.bottom),
            (r.left, r.bottom),
        ]
        .map(sk::Point::from),
        true,
        None,
        None,
    )
}

fn edging(lcd: bool) -> sk::font::Edging {
    if lcd {
        sk::font::Edging::SubpixelAntiAlias
    } else {
        sk::font::Edging::AntiAlias
    }
}

type LabelRun = (usize, u32, Ink, Vec<u16>, Vec<sk::Point>);
fn label_runs(
    n: &Node,
    buf: &text::Buffer,
    scale: f32,
    device_scale: f32,
    ink: Ink,
    device_text: bool,
) -> Vec<LabelRun> {
    let mut offset = n.lcd_offset(scale);
    // The canvas cancels a uniform shrink around the local envelope
    // before drawing device-sized glyphs. Preserve the remainder of the
    // logical origin and inset until the final translation is applied.
    let shrinking = scale != device_scale;
    if shrinking && let Some(local) = n.local {
        let edges = local.edges();
        let factor = scale / device_scale;
        for i in 0..2 {
            let inset = n.text_insets[i] * scale;
            let shift = if i == 0 {
                Node::shift_pixels(n.paint_shift)
            } else {
                0.
            };
            offset[i] = (n.layout_bounds[i] * device_scale + shift - edges[i] as f32) * factor
                + inset
                - inset.round();
        }
    }
    // A transformed label has an outward-rounded local envelope, not
    // the snapped logical origin used by lcd_offset. Restore the actual
    // inline start before the canvas applies the device translation.
    // A whole-pixel translation must preserve the same glyph positions
    // as the untranslated label, including when drawn in grayscale.
    let translated = n.transformed
        && n.world.is_translate()
        && n.world.tx.fract() == 0.
        && n.world.ty.fract() == 0.;
    if !shrinking
        && (device_text || translated)
        && let Some(local) = n.local
    {
        let origin = ((n.layout_bounds[0] + 0.5).floor() * scale).round();
        offset[0] += origin + Node::shift_pixels(n.paint_shift) - local.edges()[0] as f32;
    }
    let mut runs: Vec<LabelRun> = Vec::new();
    let grid = if n.device_metrics {
        scale / device_scale
    } else {
        scale
    };
    for line in paint::aligned_runs(buf, grid) {
        let (x, y) = n.text_origin(line.line_i, scale, line.baseline);
        for glyph in &line.glyphs {
            let pos = glyph.physical((x + offset[0], (y + offset[1]).round()));
            let key = pos.cache_key;
            if runs.last().is_none_or(|a| {
                (a.0, a.1, a.2) != (key.font_id, key.font_size_bits, glyph.ink.unwrap_or(ink))
            }) {
                // Most labels fit a single short run. Reserve only once,
                // never once per font or tint change in a mixed line.
                let count = if runs.is_empty() {
                    runs.reserve_exact(1);
                    line.glyphs.len().min(32)
                } else {
                    0
                };
                runs.push((
                    key.font_id,
                    key.font_size_bits,
                    glyph.ink.unwrap_or(ink),
                    Vec::with_capacity(count),
                    Vec::with_capacity(count),
                ));
            }
            let row = runs.last_mut().unwrap();
            row.3.push(key.glyph_id);
            row.4.push(sk::Point::new(
                // Keep glyph advances continuous until Skia chooses a
                // strike for the final device position.
                if device_text || shrinking {
                    x + offset[0] + glyph.x
                } else {
                    pos.x as f32 + f32::from(key.phase) * 0.25
                },
                if shrinking {
                    y + offset[1] + glyph.y
                } else {
                    pos.y as f32
                },
            ));
        }
    }
    runs
}

// Select shaped clusters in visual order. The block separator is painted
// with the label's own space advance, independent of the element width.
fn document_highlight(
    n: &Node,
    fonts: &mut paint::Fonts,
    buf: &text::Buffer,
    scale: f32,
    xy: [i32; 2],
) -> Option<sk::Path> {
    let range = n.selected_text.as_ref()?;
    n.document_text?;
    let Visual::Text(_, size, weight, _) = n.visual else {
        return None;
    };
    let space = if n.selected_break {
        let blank = fonts.styled_runs(
            &n.typography,
            " ",
            size * scale,
            weight,
            &TextStyle::default(),
            None,
            &[],
            scale,
        );
        blank
            .lines
            .first()
            .map_or(0., |line| line.clusters.iter().map(|c| c.w).sum())
    } else {
        0.
    };
    let mut path = sk::PathBuilder::new();
    let grid = if n.device_metrics { 1. } else { scale };
    let edge = |v: f32| (((v / grid) + 0.5).floor() * grid).round();
    for (i, line) in buf.lines.iter().enumerate() {
        let start = n.source_line_start(line.line_i);
        let (dx, dy) = n.text_origin(line.line_i, scale, line.line_top);
        let x = xy[0] as f32 + dx + n.lcd_offset(scale)[0];
        let y = xy[1] as f32 + dy;
        let last = line.clusters.iter().map(|c| c.end).max();
        for cl in &line.clusters {
            if cl.start + start >= range.end || cl.end + start <= range.start {
                continue;
            }
            let mut l = x + cl.x;
            let mut r = l + cl.w;
            if Some(cl.end) == last && i + 1 == buf.lines.len() {
                if cl.rtl { l -= space } else { r += space }
            }
            path.add_rect(
                sk::Rect::new(edge(l), edge(y), edge(r), edge(y + line.line_height)),
                None,
                None,
            );
        }
    }
    Some(path.detach())
}

// The Windows overflow scissor can be as large as the viewport. Keep it
// for painting, but bound stable, untransformed text edits by the same
// positioned Skia strikes as draw_label. Never truncate to the line box.
pub(super) fn ink_damage(n: &Node, d: Draw, fonts: &mut paint::Fonts, scale: f32) -> Rect {
    #[cfg(windows)]
    if let Visual::Text(_, _, _, ink) = n.visual
        && paint::alpha(ink) == 255
        && n.world.is_identity()
        && !n.transformed
        && n.paint_shift == 0.
        && n.typography.as_ref().is_none_or(|t| t.spans.is_empty())
        && !n.has_editor()
        && n.selected_text.is_none()
        && !n.selected_break
        && n.text_shadows.is_none()
        && n.surface_base.is_none()
        && n.shadow_clip.is_none()
        && n.visible_axes != [false; 2]
        && d.bounds.intersection(d.clip) != Some(d.clip)
    {
        let buf = n.label_buffer(fonts, scale, n.label_width(scale));
        if buf.lines.iter().any(|l| !l.underlines.is_empty()) {
            return d.clip;
        }
        let [x, y, _, _] = d.bounds.edges();
        let [l, t, _] = n.text_insets.map(|v| (v * scale).round());
        let mut extent = d.bounds;
        for (id, size, tint, ids, positions) in label_runs(n, &buf, scale, scale, ink, false) {
            let Some(face) = fonts.system.as_ref().and_then(|s| s.faces.get(id)) else {
                return d.clip;
            };
            let Some(blob) = fonts.sk_runs.blob(
                face,
                size,
                label_lcd(n) && paint::alpha(tint) == 255,
                ids,
                positions,
            ) else {
                return d.clip;
            };
            let b = blob.bounds();
            // Include fractional strike phase and the horizontal LCD fringe.
            let Some(area) = Rect::new(
                (x as f32 + l + b.left - 2.).floor() as i32,
                (y as f32 + t + b.top - 2.).floor() as i32,
                (x as f32 + l + b.right + 2.).ceil() as i32,
                (y as f32 + t + b.bottom + 2.).ceil() as i32,
            ) else {
                return d.clip;
            };
            extent = extent.bounding_box(area);
        }
        return extent.intersection(d.clip).unwrap_or(d.clip);
    }
    #[cfg(not(windows))]
    let _ = (n, fonts, scale);
    d.clip
}

#[allow(clippy::too_many_arguments)]
fn draw_label(
    canvas: &sk::Canvas,
    n: &Node,
    fonts: &mut paint::Fonts,
    scale: f32,
    device_scale: f32,
    xy: [i32; 2],
    ink: Ink,
    accent: u32,
    lcd: bool,
    device_text: bool,
) -> bool {
    let mut buf = n.label_buffer(fonts, scale, n.label_width(scale));
    if device_scale != scale && n.text_style.line_height.is_none() {
        std::rc::Rc::make_mut(&mut buf).snap_heights(device_scale);
    }

    let mut deco = sk::Paint::default();
    let selection = document_highlight(n, fonts, &buf, scale, xy);
    if let Some(path) = &selection {
        canvas.draw_path(path, deco.set_color(sk::Color::from_argb(204, 0, 65, 198)));
    } else if let Some(range) = &n.selected_text {
        deco.set_color(color(Ink::Accent, accent)).set_alpha(88);
        for line in &buf.lines {
            let start = n.source_line_start(line.line_i);
            let (x, y) = n.text_origin(line.line_i, scale, line.line_top);
            for cl in &line.clusters {
                if cl.start + start < range.end && cl.end + start > range.start {
                    canvas.draw_rect(
                        sk::Rect::from_xywh(
                            xy[0] as f32 + x + cl.x,
                            xy[1] as f32 + y,
                            cl.w,
                            line.line_height,
                        ),
                        &deco,
                    );
                }
            }
        }
    }
    let runs = label_runs(n, &buf, scale, device_scale, ink, device_text);
    let Some(system) = fonts.system.as_ref() else {
        return runs.is_empty();
    };
    // Only decorations need access to all the blobs before painting.
    let decorated = buf.lines.iter().any(|line| !line.underlines.is_empty());
    let mut pending = Vec::new();
    let mark = canvas.save();
    if let Some(shadows) = &n.text_shadows {
        // The shadows of one text run share the same glyph and decoration
        // alpha. Chaining them would cast shadows of the preceding shadows.
        let mut layers = Vec::with_capacity(shadows.len() + 1);
        for sh in shadows.iter().rev() {
            let Some(shadow) = shadow_filter(
                [sh.x * scale, sh.y * scale],
                sh.blur * scale * 0.5,
                color(sh.color, accent),
                None,
            ) else {
                return false;
            };
            layers.push(Some(shadow));
        }
        layers.push(None);
        let Some(fx) = sk::image_filters::merge(layers, None) else {
            return false;
        };
        let mut p = sk::Paint::default();
        p.set_image_filter(fx);
        canvas.save_layer(&sk::canvas::SaveLayerRec::default().paint(&p));
    }
    let origin = (xy[0] as f32, xy[1] as f32);
    let lcd_backdrop = lcd
        && (n.selected_text.is_some()
            || n.text_background.is_some()
            || n.typography
                .as_ref()
                .is_some_and(|t| t.spans.iter().any(|span| span.background.is_some())));
    let draw = |blob: &strikes::Strike, tint| {
        if let Some(path) = &selection {
            let save = canvas.save();
            canvas.clip_path(path, sk::ClipOp::Difference, false);
            blob.draw(canvas, origin, color(tint, accent), lcd_backdrop);
            canvas.restore_to_count(save);
            let save = canvas.save();
            canvas.clip_path(path, None, false);
            blob.draw(canvas, origin, sk::Color::WHITE, lcd_backdrop);
            canvas.restore_to_count(save);
        } else {
            blob.draw(canvas, origin, color(tint, accent), lcd_backdrop);
        }
    };
    for (id, size, tint, ids, positions) in runs {
        let Some(blob) = fonts.sk_runs.blob(
            &system.faces[id],
            size,
            lcd && paint::alpha(tint) == 255,
            ids,
            positions,
        ) else {
            return false;
        };
        if decorated {
            pending.push((blob, tint));
        } else {
            draw(&blob, tint);
        }
    }
    if decorated {
        let save = canvas.save();
        canvas.translate(origin);
        let grid = if n.device_metrics { 1. } else { device_scale };
        for line in paint::aligned_runs(&buf, grid) {
            let (x, y) = n.text_origin(line.line_i, scale, line.baseline);
            for rule in &line.underlines {
                let [l, t, r, b] = rule.bounds((x, y));
                let stamp = canvas.save();
                let (start, end) = if rule.solid {
                    (l as f32, r as f32)
                } else {
                    // Ask the same shaped glyphs that Skia will draw where
                    // their outlines cross the underline. Avoid descenders
                    // by one stroke thickness on either side.
                    let gap = (b - t) as f32;
                    for (blob, _) in &pending {
                        for span in blob
                            .get_intercepts([t as f32, b as f32], None)
                            .as_chunks::<2>()
                            .0
                        {
                            canvas.clip_rect(
                                sk::Rect::new(span[0] - gap, t as f32, span[1] + gap, b as f32),
                                sk::ClipOp::Difference,
                                false,
                            );
                        }
                    }
                    (x + rule.x, x + rule.end)
                };
                deco.set_color(color(rule.ink, accent))
                    .set_anti_alias(!rule.solid);
                let bounds = sk::Rect::new(start, t as f32, end, b as f32);
                if rule.solid {
                    canvas.draw_rect(bounds, &deco);
                } else {
                    canvas.draw_path(&rect_contour(bounds), &deco);
                }
                canvas.restore_to_count(stamp);
            }
        }
        canvas.restore_to_count(save);
        for (blob, tint) in pending {
            draw(&blob, tint);
        }
    }
    canvas.restore_to_count(mark);
    true
}

pub(super) fn device_path(
    src: &crate::ui::graphics::Path,
    rule: crate::ui::graphics::FillRule,
    matrix: crate::ui::graphics::Transform,
) -> sk::Path {
    let path = src.native().with_fill_type(match rule {
        crate::ui::graphics::FillRule::EvenOdd => sk::PathFillType::EvenOdd,
        crate::ui::graphics::FillRule::Winding => sk::PathFillType::Winding,
    });
    if matrix.is_identity() {
        path
    } else {
        path.with_transform(&self::matrix(matrix))
    }
}
/// Obtain one outline for drawing, recording and point queries. The public
/// path representation has no rational conic, so Skia subdivides round
/// joins and caps before they cross that boundary.
pub(super) fn stroke_outline(
    src: &crate::ui::graphics::Path,
    style: &resources::Stroke,
    scale: f32,
) -> Option<crate::ui::graphics::Path> {
    use crate::ui::graphics::{LineCap, LineJoin};
    if !(style.width > 0.
        && style.width.is_finite()
        && scale.is_finite()
        && style.miter_limit.is_finite())
    {
        return None;
    }
    let mut input = device_path(
        src,
        crate::ui::graphics::FillRule::Winding,
        Matrix::identity(),
    );
    if let Some(dash) = &style.dash {
        // Filter the centreline before applying caps and joins. The
        // hit-test and the recorded path consume this very same outline.
        // A hairline record prevents DashPathEffect from filling the
        // stroke directly. Include zero-width and zero-height contours.
        let effect = sk::PathEffect::dash(&dash.intervals, dash.phase)?;
        let mut record = sk::StrokeRec::new_hairline();
        record.set_res_scale(scale);
        let cull = input.bounds().with_outset((1., 1.));
        let (mut dashed, _) = effect.filter_path(&input, &record, cull)?;
        input = dashed.detach();
    }
    let mut paint = sk::Paint::default();
    paint
        .set_style(sk::PaintStyle::Stroke)
        .set_stroke_width(style.width)
        .set_stroke_miter(style.miter_limit.max(0.))
        .set_stroke_cap(match style.line_cap {
            LineCap::Butt => sk::PaintCap::Butt,
            LineCap::Round => sk::PaintCap::Round,
            LineCap::Square => sk::PaintCap::Square,
        })
        .set_stroke_join(match style.line_join {
            LineJoin::Miter => sk::PaintJoin::Miter,
            LineJoin::Round => sk::PaintJoin::Round,
            LineJoin::Bevel => sk::PaintJoin::Bevel,
            LineJoin::MiterClip => sk::PaintJoin::Miter,
        });
    let mut dst = sk::PathBuilder::new();
    if !sk::path_utils::fill_path_with_paint(
        &input,
        &paint,
        &mut dst,
        None,
        sk::Matrix::scale((scale, scale)),
    ) {
        return None;
    }
    let mut outline = dst.detach();
    if style.line_join == LineJoin::MiterClip {
        outline = super::graphics::clipped::clip(&input, outline, style.width, style.miter_limit)?;
    }
    outline_path(&outline, style.width * scale)
}

pub(super) fn outline_path(
    outline: &sk::Path,
    device_width: f32,
) -> Option<crate::ui::graphics::Path> {
    quadratic_path(outline, Some(device_width))
}

pub(super) fn quadratic_path(
    outline: &sk::Path,
    stroke_width: Option<f32>,
) -> Option<crate::ui::graphics::Path> {
    use sk::PathVerb as V;
    let mut builder = crate::ui::graphics::PathBuilder::new();
    for rec in outline.iter() {
        match (rec.verb(), rec.points()) {
            (V::Move, [p]) => builder.move_to(p.x, p.y),
            (V::Line, [_, p]) => builder.line_to(p.x, p.y),
            (V::Quad, [_, p, q]) => builder.quad_to(p.x, p.y, q.x, q.y),
            (V::Cubic, [_, p, q, r]) => builder.cubic_to(p.x, p.y, q.x, q.y, r.x, r.y),
            (V::Conic, [a, b, c]) => {
                let mut quads = [sk::Point::default(); 65];
                // Skia supports up to 32 quadratic segments per conic.
                let level = if let Some(device_width) = stroke_width {
                    (device_width.log2() * 0.25).ceil().clamp(1., 5.) as usize
                } else {
                    // Floater bound for the Skia conic. Preserve the public
                    // quarter-pixel ellipse tolerance and segment budget.
                    let w = rec.conic_weight();
                    let delta = w - 1.;
                    let scale = delta / (4. * (2. + delta));
                    let x = (a.x - 2. * b.x + c.x) * scale;
                    let y = (a.y - 2. * b.y + c.y) * scale;
                    let mut error = (x * x + y * y).sqrt();
                    let mut level = 0;
                    while error > 0.25 && level < 4 {
                        level += 1;
                        error *= 0.25;
                    }
                    level.max(1)
                };
                let count = sk::Path::convert_conic_to_quads(
                    *a,
                    *b,
                    *c,
                    rec.conic_weight(),
                    &mut quads,
                    level,
                )?;
                for pair in quads[1..1 + count * 2].as_chunks::<2>().0 {
                    builder.quad_to(pair[0].x, pair[0].y, pair[1].x, pair[1].y);
                }
            }
            (V::Close, _) => builder.close(),
            _ => return None,
        }
    }
    builder.finish()
}

// Non-overlapping writes are valid no-ops. Skip them before passing an
// extreme signed origin to Skia, whose clipping arithmetic uses i32.
fn overlaps([x, y]: [i32; 2], [w, h]: [u32; 2], dest: &Pixmap) -> bool {
    x < dest.width() as i32
        && y < dest.height() as i32
        && i64::from(x) + i64::from(w) > 0
        && i64::from(y) + i64::from(h) > 0
}

fn rgba_info([w, h]: [u32; 2], alpha: sk::AlphaType) -> sk::ImageInfo {
    sk::ImageInfo::new((w as i32, h as i32), sk::ColorType::RGBA8888, alpha, None)
}

/// Use disjoint Skia input/output borrows while keeping an owned
/// SurfaceBitmap's allocation. Each chunk contains whole packed pixels.
pub(super) fn premultiply(bytes: &mut [u8]) -> Result<(), Error> {
    let limit = bytes.len().clamp(4, 64 * 1024);
    let mut scratch = std::vec![0u8; limit];
    for chunk in bytes.chunks_mut(limit) {
        let size = [(chunk.len() / 4) as u32, 1];
        let src = rgba_info(size, sk::AlphaType::Unpremul);
        let dst = rgba_info(size, sk::AlphaType::Premul);
        let out = &mut scratch[..chunk.len()];
        let map = sk::Pixmap::new(&src, chunk, src.min_row_bytes()).ok_or(Error::Surface)?;
        if !map.read_pixels(&dst, out, dst.min_row_bytes(), (0, 0)) {
            return Err(Error::Surface);
        }
        chunk.copy_from_slice(out);
    }
    Ok(())
}

pub(super) fn write_rgba(
    dst: &mut Pixmap,
    at: [i32; 2],
    size: [u32; 2],
    bytes: &[u8],
) -> Result<(), Error> {
    if !overlaps(at, size, dst) {
        return Ok(());
    }
    let straight = rgba_info(size, sk::AlphaType::Unpremul);
    let mut ok = false;
    on_pixmap(dst, |c| {
        ok = c.write_pixels(&straight, bytes, straight.min_row_bytes(), (at[0], at[1]));
    });
    ok.then_some(()).ok_or(Error::Surface)
}

// The destination owns the mutable borrow. This way a tiny region read
// never allocates a second copy of the entire source bitmap.
pub(super) fn read_rgba(
    src: &Pixmap,
    at: [i32; 2],
    size: [u32; 2],
    out: &mut [u8],
) -> Result<(), Error> {
    if !overlaps(at, size, src) {
        return Ok(());
    }
    let straight = rgba_info(size, sk::AlphaType::Unpremul);
    let mut target = sk::surfaces::wrap_pixels(&straight, out, straight.min_row_bytes(), None)
        .ok_or(Error::Surface)?;
    let info = rgba_info([src.width(), src.height()], sk::AlphaType::Premul);
    target
        .canvas()
        .write_pixels(&info, src.data(), info.min_row_bytes(), (-at[0], -at[1]))
        .then_some(())
        .ok_or(Error::Surface)
}

pub(super) fn on_pixmap(
    dst: &mut crate::ui::graphics::Pixmap,
    paint: impl FnOnce(&sk::Canvas),
) -> bool {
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
/// The framebuffer is opaque 0x00RRGGBB. Export via Skia, independent of
/// any unused high bytes in a software frame or a GPU readback.
#[cfg(feature = "png")]
pub(super) fn encode_frame(pixels: &[u32], width: u32, height: u32) -> Result<Vec<u8>, Error> {
    let info = sk::ImageInfo::new(
        (width as i32, height as i32),
        sk::ColorType::BGRA8888,
        sk::AlphaType::Opaque,
        None,
    );
    // SkPixmap requires a mutable borrow, while Scene::save takes &self.
    let mut copy = pixels.to_vec();
    let pix = sk::Pixmap::new(
        &info,
        bytemuck::cast_slice_mut(&mut copy),
        info.min_row_bytes(),
    )
    .ok_or(Error::Surface)?;
    let mut bytes = Vec::new();
    sk::png_encoder::encode(&pix, &mut bytes, &Default::default())
        .then_some(bytes)
        .ok_or(Error::Image)
}

pub(super) fn blit(
    dst: &mut Pixmap,
    src: &Pixmap,
    [x, y]: [i32; 2],
    alpha: f32,
    mode: BlendMode,
) -> bool {
    let Some(image) = bitmap(src) else {
        return false;
    };
    on_pixmap(dst, |c| {
        let mut paint = sk::Paint::default();
        paint.set_alpha_f(alpha).set_blend_mode(blend(mode));
        c.draw_image(image, (x as f32, y as f32), Some(&paint));
    })
}
fn shape_path(shape: &vector::Shape, transform: Matrix) -> sk::Path {
    if let Some((center, radius)) = shape.circle
        && let Some(primitives::Boundary::Circle([x, y], r)) =
            primitives::Boundary::circle(transform, center, radius)
    {
        return sk::Path::circle((x, y), r, None);
    }
    device_path(&shape.path, shape.rule, transform)
}

// A complete arc and an ellipse primitive describe the same filled disk.
// Keep its device-space coverage independent of the path construction API.
fn solid_disk(c: &sk::Canvas, boundary: Option<primitives::Boundary>, p: &sk::Paint) -> bool {
    let Some(primitives::Boundary::Circle([x, y], r)) = boundary else {
        return false;
    };
    p.shader().is_none()
        && contour::fill(
            c,
            sk::RRect::new_oval(sk::Rect::new(x - r, y - r, x + r, y + r)),
            p.color(),
        )
}

fn draw_vector(c: &sk::Canvas, v: &Vector, m: Matrix, accent: u32) {
    let mut brush = sk::Paint::default();
    brush.set_anti_alias(true);
    for (shape, local) in v.instances() {
        brush.set_color(color(shape.ink, accent));
        let transform = m.pre_concat(local);
        if let Some((center, radius)) = shape.circle
            && solid_disk(
                c,
                primitives::Boundary::circle(transform, center, radius),
                &brush,
            )
        {
            continue;
        }
        if let Some(primitives::Boundary::Triangle(points)) = shape.device_boundary(transform)
            && triangle::draw(c, points, brush.color())
        {
            continue;
        }
        let path = shape_path(shape, transform);
        // Retain a single box through picture playback. A collinear
        // polyline stroke can contain additional vertices on the sides;
        // independently rasterizing the split edges introduces AA seams
        // when a subsequent device transform exchanges the axes.
        if path.count_points() > 5
            && let Some((bounds, _, _)) = path.is_rect()
        {
            c.draw_rect(bounds, &brush);
        } else {
            c.draw_path(&path, &brush);
        }
    }
}

pub(super) fn graphic_layer(
    dst: &mut Pixmap,
    parts: &[Vector],
    clips: &[(crate::ui::graphics::Path, crate::ui::graphics::FillRule)],
    effects: &[Effect],
    t: Matrix,
    scale: f32,
    accent: u32,
) -> bool {
    on_pixmap(dst, |c| {
        for (path, rule) in clips {
            c.clip_path(&device_path(path, *rule, t), None, true);
        }
        let saved = c.save();
        if !effects.is_empty() {
            let chain = effects
                .iter()
                .fold(None, |chain, fx| filter(fx, scale, accent, chain));
            let mut paint = sk::Paint::default();
            paint.set_image_filter(chain);
            c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&paint));
        }
        for v in parts {
            draw_vector(c, v, t, accent);
        }
        c.restore_to_count(saved);
    })
}

pub(super) fn vector_tile(
    dst: &mut crate::ui::graphics::Pixmap,
    v: &Vector,
    m: crate::ui::graphics::Transform,
    accent: u32,
) -> bool {
    on_pixmap(dst, |c| draw_vector(c, v, m, accent))
}

pub(super) fn blend(mode: BlendMode) -> sk::BlendMode {
    match mode {
        BlendMode::Clear => sk::BlendMode::Clear,
        BlendMode::Source => sk::BlendMode::Src,
        BlendMode::Destination => sk::BlendMode::Dst,
        BlendMode::SourceOver => sk::BlendMode::SrcOver,
        BlendMode::DestinationOver => sk::BlendMode::DstOver,
        BlendMode::SourceIn => sk::BlendMode::SrcIn,
        BlendMode::DestinationIn => sk::BlendMode::DstIn,
        BlendMode::SourceOut => sk::BlendMode::SrcOut,
        BlendMode::DestinationOut => sk::BlendMode::DstOut,
        BlendMode::SourceAtop => sk::BlendMode::SrcATop,
        BlendMode::DestinationAtop => sk::BlendMode::DstATop,
        BlendMode::Xor => sk::BlendMode::Xor,
        BlendMode::Plus => sk::BlendMode::Plus,
        BlendMode::Modulate => sk::BlendMode::Modulate,
        BlendMode::Screen => sk::BlendMode::Screen,
        BlendMode::Overlay => sk::BlendMode::Overlay,
        BlendMode::Darken => sk::BlendMode::Darken,
        BlendMode::Lighten => sk::BlendMode::Lighten,
        BlendMode::ColorDodge => sk::BlendMode::ColorDodge,
        BlendMode::ColorBurn => sk::BlendMode::ColorBurn,
        BlendMode::HardLight => sk::BlendMode::HardLight,
        BlendMode::SoftLight => sk::BlendMode::SoftLight,
        BlendMode::Difference => sk::BlendMode::Difference,
        BlendMode::Exclusion => sk::BlendMode::Exclusion,
        BlendMode::Multiply => sk::BlendMode::Multiply,
        BlendMode::Hue => sk::BlendMode::Hue,
        BlendMode::Saturation => sk::BlendMode::Saturation,
        BlendMode::Color => sk::BlendMode::Color,
        BlendMode::Luminosity => sk::BlendMode::Luminosity,
    }
}

pub(super) fn matrix(m: Matrix) -> sk::Matrix {
    sk::Matrix::new_all(m.sx, m.kx, m.tx, m.ky, m.sy, m.ty, 0., 0., 1.)
}
// Integer offsets need no second translation. Keep fractional sampling
// explicit: a drop-shadow offset can snap when an image filter is merged
// back over a rounded source in a cropped save layer.
pub(super) fn shadow_filter(
    offset: [f32; 2],
    sigma: f32,
    tint: sk::Color,
    input: Option<sk::ImageFilter>,
) -> Option<sk::ImageFilter> {
    let delta = (offset[0], offset[1]);
    let integral = offset.iter().all(|v| v.fract() == 0.);
    let shadow = sk::image_filters::drop_shadow_only(
        if integral { delta } else { (0., 0.) },
        (sigma, sigma),
        tint,
        None,
        input,
        None,
    )?;
    if integral {
        return Some(shadow);
    }
    let shifted = sk::image_filters::matrix_transform(
        &sk::Matrix::translate(delta),
        sk::FilterMode::Linear,
        shadow,
    )?;
    // A hard shadow at a fractional origin has a sampled alpha mask.
    // Materialize its RGBA8 precision before source-over. Without this
    // boundary Ganesh may fuse the linear sample into the final blend.
    if sigma == 0. {
        let identity = std::array::from_fn::<_, 256, _>(|i| i as u8);
        let rgba8 = sk::color_filters::table_argb(&identity, &identity, &identity, &identity)?;
        sk::image_filters::color_filter(rgba8, shifted, None)
    } else {
        Some(shifted)
    }
}
// CSS Gaussian blur requires a sampled normal distribution. The native
// box approximation has different edge values (blur_step, backdrop_halo).
// Only describe a bounded filter here. Skia owns every sample, edge,
// intermediate surface and blend. Larger supports use its scalable blur.
pub(super) fn gaussian_filter(
    sigma: f32,
    mode: sk::TileMode,
    input: Option<sk::ImageFilter>,
) -> Option<sk::ImageFilter> {
    use sk::image_filters as f;
    if sigma <= 0. {
        return input;
    }
    // Skia's small convolution path accepts at most 28 coefficients.
    const TAPS: usize = 28;
    let radius = (sigma * 3.).ceil();
    if !radius.is_finite() || radius > ((TAPS - 1) / 2) as f32 {
        return f::blur((sigma, sigma), mode, input, None);
    }
    let radius = radius as i32;
    let n = 2 * radius + 1;
    let mut weights = [0_f32; TAPS];
    let axis = &mut weights[..n as usize];
    for (v, x) in axis.iter_mut().zip(-radius..=radius) {
        *v = (-0.5 * (x as f32 / sigma).powi(2)).exp();
    }
    let sum: f32 = axis.iter().sum();
    axis.iter_mut().for_each(|v| *v /= sum);
    let convolution = |w, h, k: &[f32], src| {
        f::matrix_convolution((w, h), k, 1., 0., (w / 2, h / 2), mode, true, src, None)
    };
    if (n * n) as usize <= TAPS {
        // One pass avoids quantizing the horizontal result to RGBA8.
        let mut square = [0.; TAPS];
        for (row, y) in square.chunks_exact_mut(axis.len()).zip(axis.iter()) {
            for (v, x) in row.iter_mut().zip(axis.iter()) {
                *v = x * y;
            }
        }
        return convolution(n, n, &square[..(n * n) as usize], input);
    }
    let horizontal = convolution(n, 1, axis, input)?;
    convolution(1, n, axis, Some(horizontal))
}
pub(super) fn filter(
    fx: &Effect,
    scale: f32,
    accent: u32,
    input: Option<sk::ImageFilter>,
) -> Option<sk::ImageFilter> {
    use sk::image_filters as f;
    match *fx {
        Effect::GaussianBlur(s) => gaussian_filter(scale * s, sk::TileMode::Decal, input),
        Effect::Blur(s) if scale * s <= 0. => input,
        Effect::Blur(s) => f::blur((scale * s, scale * s), sk::TileMode::Decal, input, None),
        Effect::Shadow([x, y], s, ink) => {
            // Blur the source alpha before tinting. The default Skia drop
            // shadow uses a box approximation even for compact CSS kernels.
            let sigma = s * scale * 0.5;
            let mask = if sigma > 0. {
                Some(gaussian_filter(sigma, sk::TileMode::Decal, input.clone())?)
            } else {
                input.clone()
            };
            let shadow = shadow_filter([x * scale, y * scale], 0., color(ink, accent), mask)?;
            f::merge([Some(shadow), input], None)
        }
        Effect::ColorMatrix(m) => {
            f::color_filter(sk::color_filters::matrix_row_major(&m, None), input, None)
        }
        Effect::ComponentTransfer(a, b) => {
            // CSS component transfer truncates each straight channel before
            // premultiplication. A matrix would defer rounding until output.
            let table = |i: usize| {
                std::array::from_fn::<_, 256, _>(|v| (v as f32 * a[i] + b[i] * 255.) as u8)
            };
            let lut = sk::color_filters::table_argb(&table(3), &table(0), &table(1), &table(2))?;
            f::color_filter(lut, input, None)
        }
    }
}

#[cfg(any(feature = "text-input", test))]
fn glyph_font(fonts: &paint::Fonts, key: text::CacheKey) -> Option<sk::Font> {
    Some(
        fonts
            .system
            .as_ref()?
            .faces
            .get(key.font_id)?
            .font(f32::from_bits(key.font_size_bits)),
    )
}
#[cfg(feature = "text-input")]
fn editor(scene: &mut Scene, h: Handle, c: &sk::Canvas, _index: usize) -> Option<()> {
    #[cfg(windows)]
    let (lcd, deferred, gray) = {
        let node = &scene.nodes[&h.1];
        let field = node.editor.as_ref()?;
        let opaque = matches!(node.visual, Visual::Panel(bg,_) if paint::alpha(bg)==255);
        let deferred = scene.can_defer_editor_lcd(h);
        #[cfg(feature = "vulkan")]
        let deferred = deferred && c.recording_context().is_none();
        let gray = deferred && scene.overlay_editors.binary_search(&_index).is_ok();
        (
            (field.subpixel || field.is_password())
                && field.layout_padding
                && !node.gray_foreground
                && !gray
                && !node.transformed
                && node.opacity == 1.
                && node.gradient.is_none()
                && (opaque || deferred),
            deferred,
            gray,
        )
    };
    #[cfg(not(windows))]
    let lcd = false;
    let focused = scene.focused() == Some(h);
    let n = scene.nodes.get_mut(&h.1)?;
    #[cfg(windows)]
    {
        // refresh_caret_overlay compares the last submitted mode with
        // this frame's group decision, including newly uncovered siblings.
        let e = n.editor.as_mut()?;
        e.deferred_lcd = deferred;
        e.grayscale_layer = gray;
    }
    let r = rect(n.local?);
    c.translate((r.left, r.top));
    field(
        &mut scene.fonts,
        n,
        scene.scale,
        focused,
        scene.accent,
        scene.layout.layout(h.1).ok()?.border,
        c,
        lcd,
    )
}

#[cfg(feature = "text-input")]
#[allow(clippy::too_many_arguments)]
pub(super) fn field(
    fonts: &mut paint::Fonts,
    n: &mut Node,
    scale: f32,
    focused: bool,
    accent: u32,
    border: taffy::Rect<f32>,
    c: &sk::Canvas,
    lcd: bool,
) -> Option<()> {
    let mut batch = FieldBatch {
        #[cfg(windows)]
        subpixel: n.editor.as_ref()?.subpixel,
        #[cfg(windows)]
        caret_group: n.editor.as_ref()?.grayscale_layer,
        ..Default::default()
    };
    fonts.field(n, scale, focused, accent, border, &mut |g, bounds, col| {
        batch.push(g, bounds, col)
    });
    // An unpadded editor can have a rounded background without any
    // visible ink in the corners. Test Skia's clipped glyph bounds, not
    // the whole line box. Keep one edging policy for the entire field.
    let mut lcd = lcd;
    if lcd {
        let r = rect(n.local?);
        let edge = retained::composite::shape(n, sk::Rect::from_wh(r.width(), r.height()), scale);
        if !edge.is_rect() {
            lcd = batch.inside(fonts, edge)?;
        }
    }
    batch.draw(fonts, c, lcd)
}

#[cfg(feature = "text-input")]
struct FieldOp {
    clip: sk::Rect,
    color: sk::Color,
    font: Option<text::CacheKey>,
    glyphs: std::ops::Range<usize>,
}

#[cfg(feature = "text-input")]
#[derive(Default)]
struct FieldBatch {
    #[cfg(windows)]
    caret_group: bool,
    #[cfg(windows)]
    subpixel: bool,
    ops: Vec<FieldOp>,
    ids: Vec<u16>,
    points: Vec<sk::Point>,
}

#[cfg(feature = "text-input")]
impl FieldBatch {
    fn push(&mut self, glyph: Option<text::PhysicalGlyph>, bounds: [f32; 4], col: text::Color) {
        let [x, y, r, b] = bounds;
        let clip = sk::Rect::new(x, y, r, b);
        let color = sk::Color::from_argb(col.a(), col.r(), col.g(), col.b());
        let start = self.ids.len();
        if let Some(g) = &glyph {
            let key = g.cache_key;
            self.ids.push(key.glyph_id);
            // Phase belongs to the position. Adjacent glyphs need not share it.
            self.points.push(sk::Point::new(
                g.x as f32 + key.phase as f32 * 0.25,
                g.y as f32,
            ));
            if let Some(last) = self.ops.last_mut()
                && let Some(prev) = last.font
                && prev.font_id == key.font_id
                && prev.font_size_bits == key.font_size_bits
                && last.clip == clip
                && last.color == color
                && last.glyphs.len() < 1024
            {
                last.glyphs.end += 1;
                return;
            }
        }
        self.ops.push(FieldOp {
            clip,
            color,
            font: glyph.map(|g| g.cache_key),
            glyphs: start..self.ids.len(),
        });
    }

    fn inside(&self, fonts: &paint::Fonts, edge: sk::RRect) -> Option<bool> {
        let mut bounds = Vec::new();
        for op in &self.ops {
            let Some(key) = op.font else { continue };
            let mut font = glyph_font(fonts, key)?;
            font.set_subpixel(true).set_edging(edging(true));
            bounds.resize(op.glyphs.len(), sk::Rect::default());
            font.get_bounds(&self.ids[op.glyphs.clone()], &mut bounds, None);
            for (ink, pos) in bounds.iter_mut().zip(&self.points[op.glyphs.clone()]) {
                ink.offset(*pos);
                if ink.intersect(op.clip) && !edge.contains(*ink) {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    fn draw(&self, fonts: &paint::Fonts, c: &sk::Canvas, lcd: bool) -> Option<()> {
        let mut paint = sk::Paint::default();
        // Use the same coverage as a label when the whole glyph stream is
        // opaque. A mixed stream must preserve the per-glyph Skia blending
        // across changes in ink alpha, including overlapping glyphs.
        let opaque_lcd = lcd
            && self
                .ops
                .iter()
                .all(|op| op.font.is_none() || op.color.a() == 255);
        for op in &self.ops {
            paint.set_color(op.color);
            if let Some(key) = op.font {
                let mut font = glyph_font(fonts, key)?;
                font.set_subpixel(true)
                    .set_edging(edging(lcd && op.color.a() == 255));
                let mark = c.save();
                c.clip_rect(
                    op.clip,
                    None,
                    op.clip.left.fract() != 0.
                        || op.clip.right.fract() != 0.
                        || op.clip.top.fract() != 0.
                        || op.clip.bottom.fract() != 0.,
                );
                let ids = &self.ids[op.glyphs.clone()];
                let points = &self.points[op.glyphs.clone()];
                #[cfg(windows)]
                if self.caret_group && !lcd && op.color.a() == 255 {
                    // A separate caret foreground is transparent. Draw the same
                    // spatial samples as a label into a neutral layer.
                    font.set_edging(edging(true));
                    c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&op.clip));
                    c.clear(sk::Color::TRANSPARENT);
                    c.draw_glyphs_at(
                        ids,
                        points,
                        (0., 0.),
                        &font,
                        &strikes::opaque_strike(op.color),
                    );
                    c.restore_to_count(mark);
                    continue;
                }
                if cfg!(windows)
                    && opaque_lcd
                    && let Some(layers) = strikes::lcd_layers(&font, ids, points)
                {
                    strikes::draw_layers(c, &layers, (0., 0.), op.color, false);
                    c.restore_to_count(mark);
                    continue;
                }
                #[cfg(windows)]
                if lcd
                    && self.subpixel
                    && op.color.a() != 255
                    && strikes::translucent_field_run(c, ids, points, &font, &paint)
                {
                    c.restore_to_count(mark);
                    continue;
                }
                // Keep the shader local so it cannot affect carets or selections.
                let strike = opaque_lcd.then(|| strikes::opaque_strike(op.color));
                c.draw_glyphs_at(
                    ids,
                    points,
                    (0., 0.),
                    &font,
                    strike.as_ref().unwrap_or(&paint),
                );
                c.restore_to_count(mark);
            } else if [op.clip.left, op.clip.top, op.clip.right, op.clip.bottom]
                .iter()
                .any(|v| v.fract() != 0.)
            {
                // A fractional insertion bar is a single contour. Its
                // corners use the nearest edge, not two multiplied ramps.
                if !contour::fill(c, sk::RRect::new_rect(op.clip), op.color) {
                    paint.set_anti_alias(true);
                    c.draw_rect(op.clip, &paint);
                    paint.set_anti_alias(false);
                }
            } else if op.color.a() != 255 {
                // Quantize the premultiplied source and the retained
                // backdrop independently before adding their channels.
                paint.set_blend_mode(sk::BlendMode::DstOut);
                c.draw_rect(op.clip, &paint);
                paint.set_blend_mode(sk::BlendMode::Plus);
                c.draw_rect(op.clip, &paint);
                paint.set_blend_mode(sk::BlendMode::SrcOver);
            } else {
                c.draw_rect(op.clip, &paint);
            }
        }
        Some(())
    }
}

/// Rasterize a glyph for a host-owned atlas using the same font and phase as
/// the display list. Atlas entries are portable premultiplied RGBA, never LCD.
#[cfg(test)]
pub(super) fn atlas_glyph(
    fonts: &mut paint::Fonts,
    key: text::CacheKey,
    ink: u32,
    limit: i32,
) -> Result<Option<(Pixmap, [i32; 2])>, Error> {
    let mut font = glyph_font(fonts, key).ok_or(Error::Surface)?;
    font.set_subpixel(true).set_edging(edging(false));
    let ids = [key.glyph_id];
    let [r, g, b, a] = ink.to_be_bytes();
    let mut paint = sk::Paint::default();
    paint
        .set_color(sk::Color::from_argb(a, r, g, b))
        .set_anti_alias(true);
    let mut bounds = [sk::Rect::default()];
    font.get_bounds(&ids, &mut bounds, Some(&paint));
    let mut b = bounds[0];
    if b.is_empty() {
        return Ok(None);
    }
    let phase = key.phase as f32 * 0.25;
    b.offset((phase, 0.));
    let area = sk::IRect::new(
        b.left.floor() as i32,
        b.top.floor() as i32,
        b.right.ceil() as i32,
        b.bottom.ceil() as i32,
    );
    let (w, h) = (area.width(), area.height());
    if w <= 0 || h <= 0 || w > limit || h > limit {
        return Err(Error::Surface);
    }
    let mut image = Pixmap::new(w as u32, h as u32).ok_or(Error::Surface)?;
    if !on_pixmap(&mut image, |c| {
        let xy = sk::Point::new(phase - area.left as f32, -(area.top as f32));
        c.draw_glyphs_at(&ids, &[xy][..], (0., 0.), &font, &paint);
    }) {
        return Err(Error::Surface);
    }
    Ok(Some((image, [area.left, area.top])))
}

// Keep an immutable owner for the full lifetime of the SkData, including
// pictures, deferred uploads and shaders retained after the caller returns.
struct SharedBitmap(Image);
impl AsRef<[u8]> for SharedBitmap {
    fn as_ref(&self) -> &[u8] {
        self.0.0.bitmap().expect("validated bitmap").data()
    }
}
#[cfg(feature = "svg")]
struct SharedSvg(Arc<Pixmap>);
#[cfg(feature = "svg")]
impl AsRef<[u8]> for SharedSvg {
    fn as_ref(&self) -> &[u8] {
        self.0.data()
    }
}
struct SharedLayer(Arc<primitives::RasterLayer>);
impl AsRef<[u8]> for SharedLayer {
    fn as_ref(&self) -> &[u8] {
        self.0.pixels.data()
    }
}
fn owned_raster(pix: &Pixmap, owner: impl AsRef<[u8]> + Send + 'static) -> Option<sk::Image> {
    let info = rgba_info([pix.width(), pix.height()], sk::AlphaType::Premul);
    sk::images::raster_from_data(&info, sk::Data::new_with_owner(owner), info.min_row_bytes())
}
pub(super) fn shared_bitmap(img: &Image) -> Option<sk::Image> {
    owned_raster(img.0.bitmap()?, SharedBitmap(img.clone()))
}
// A borrowed, mutable raster needs its own snapshot before it can be recorded.
pub(super) fn bitmap(pix: &Pixmap) -> Option<sk::Image> {
    let info = sk::ImageInfo::new(
        (pix.width() as i32, pix.height() as i32),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    sk::images::raster_from_data(&info, sk::Data::new_copy(pix.data()), info.min_row_bytes())
}
fn segments(c: &sk::Canvas, v: &Vector, r: sk::Rect, accent: u32) -> Option<()> {
    use primitives::{Geometry, Segment};
    let saved = c.save();
    c.translate((r.left, r.top));
    match v.0.as_ref() {
        Geometry::Mixed(parts) => {
            // A Drawing is one transparent surface. Blending each part
            // directly onto the parent changes coverage at overlapping edges.
            let backing = sk::Rect::from_wh(r.width(), r.height());
            c.clip_rect(backing, None, false);
            c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&backing));
            for part in parts {
                match part {
                    Segment::Layer(layer, x, y, a) => {
                        let mut p = sk::Paint::default();
                        p.set_alpha_f(*a);
                        c.draw_image(
                            owned_raster(&layer.pixels, SharedLayer(layer.clone()))?,
                            (*x as f32, *y as f32),
                            Some(&p),
                        );
                    }
                    Segment::Paths(v, a, [x, y, w, h], local, clip) => {
                        let m = c.save();
                        if let Some(clip) = clip {
                            c.clip_rect(rect(*clip), None, false);
                        }
                        c.translate((*x as f32, *y as f32));
                        c.clip_rect(sk::Rect::from_wh(*w as f32, *h as f32), None, false);
                        c.save_layer_alpha_f(None, *a);
                        if let Geometry::Packet(packet) = v.0.as_ref() {
                            for (part, _) in &packet.0 {
                                for (shape, t) in part.instances() {
                                    let mut p = sk::Paint::default();
                                    p.set_anti_alias(true).set_color(color(shape.ink, accent));
                                    c.draw_path(&shape_path(shape, local.pre_concat(t)), &p);
                                }
                            }
                        }
                        c.restore_to_count(m);
                    }
                }
            }
        }
        Geometry::Canvas(program) => {
            // Record the isolated batch on the destination Skia canvas.
            // Destination operators consume the transparent canvas, never
            // pixels belonging to its parent. Ganesh can replay this picture
            // without a CPU tile or a full-size upload.
            let [w, h] = program.size;
            let backing = sk::Rect::from_wh(w as f32, h as f32);
            c.clip_rect(backing, None, false);
            c.save_layer(&sk::canvas::SaveLayerRec::default().bounds(&backing));
            for op in &program.ops {
                if let Some(run) = &op.glyphs {
                    run.draw(c);
                    continue;
                }
                let shape = op.shape.shapes().first()?;
                let state = &op.state;
                let pattern;
                let brush = if let Some(image) = &op.image {
                    pattern = canvas::Brush::Pattern(
                        image.clone(),
                        canvas::Repeat::None,
                        Matrix::identity(),
                    );
                    &pattern
                } else {
                    &state.fill
                };
                let p = canvas_brush(brush, state.transform, state.smoothing)?;
                let mark = c.save();
                issue_path(c, state, &shape.path, shape.rule, p, false, op.boundary);
                c.restore_to_count(mark);
            }
        }
        _ => return None,
    }
    c.restore_to_count(saved);
    Some(())
}

#[allow(deprecated)]
fn canvas_brush(brush: &canvas::Brush, m: Matrix, smooth: bool) -> Option<sk::Paint> {
    use canvas::{Brush, Repeat, brush::Geometry};
    let rgba = |[r, g, b, a]: [u8; 4]| sk::Color::from_argb(a, r, g, b);
    let mut p = sk::Paint::default();
    p.set_anti_alias(true);
    let pt = |[x, y]: [f32; 2]| sk::Point::new(x, y);
    match brush {
        Brush::Solid(c) => {
            p.set_color(rgba(*c));
        }
        Brush::Gradient(g) => {
            let (at, col): (Vec<_>, Vec<_>) = g.stops.iter().map(|(f, c)| (*f, rgba(*c))).unzip();
            if col.len() < 2 {
                p.set_color(col.first().copied().unwrap_or(sk::Color::TRANSPARENT));
                return Some(p);
            }
            let tile = sk::TileMode::Clamp;
            let colors = col.as_slice();
            let at = Some(at.as_slice());
            let tr = matrix(m);
            let shader = match g.geometry {
                Geometry::Linear(a, b) => {
                    sk::gradient_shader::linear((pt(a), pt(b)), colors, at, tile, None, Some(&tr))
                }
                Geometry::Radial(a, r, b, s) => sk::gradient_shader::two_point_conical(
                    pt(a),
                    r,
                    pt(b),
                    s,
                    colors,
                    at,
                    tile,
                    None,
                    Some(&tr),
                ),
                Geometry::Conic(center, radians) => {
                    let rot = sk::Matrix::rotate_deg_pivot(radians.to_degrees(), pt(center));
                    let tr = sk::Matrix::concat(&tr, &rot);
                    if g.dither == canvas::GradientDither::Ordered {
                        let ramp = sk::gradient_shader::linear(
                            ((0., 0.), (1., 0.)),
                            colors,
                            at,
                            tile,
                            None,
                            None,
                        )?;
                        retained::sampling::sweep(ramp, center, &tr)
                    } else {
                        sk::gradient_shader::sweep(
                            pt(center),
                            colors,
                            at,
                            tile,
                            None,
                            None,
                            Some(&tr),
                        )
                    }
                }
            }?;
            if g.dither == canvas::GradientDither::Ordered {
                let delta = if let Geometry::Linear([x, y], [u, v]) = g.geometry {
                    [
                        m.sx * (u - x) + m.kx * (v - y),
                        m.ky * (u - x) + m.sy * (v - y),
                    ]
                } else {
                    [0.; 2]
                };
                p.set_shader(retained::sampling::canvas(shader, delta)?);
            } else {
                p.set_shader(shader)
                    .set_dither(g.dither == canvas::GradientDither::Native);
            }
        }
        Brush::Pattern(img, repeat, extra) => {
            let tile = |yes| {
                if yes {
                    sk::TileMode::Repeat
                } else {
                    sk::TileMode::Decal
                }
            };
            let axes = (
                tile(matches!(repeat, Repeat::Both | Repeat::X)),
                tile(matches!(repeat, Repeat::Both | Repeat::Y)),
            );
            let img = match img.0.as_ref() {
                Source::Bitmap(_) => shared_bitmap(img)?,
                #[cfg(feature = "svg")]
                Source::Vector(_) => {
                    let raster = primitives::images::intrinsic_svg(img)?;
                    owned_raster(&raster, SharedSvg(raster.clone()))?
                }
            };
            let tr = matrix(m.pre_concat(*extra));
            let sampling = if smooth {
                sk::FilterMode::Linear
            } else {
                sk::FilterMode::Nearest
            };
            p.set_shader(img.to_shader(axes, sampling, Some(&tr))?);
        }
    }
    Some(p)
}
pub(super) fn canvas_path(
    dst: &mut Pixmap,
    state: &canvas::State,
    path: &crate::ui::graphics::Path,
    rule: crate::ui::graphics::FillRule,
    (brush, transform): (&canvas::Brush, Matrix),
    clear: bool,
    boundary: Option<primitives::Boundary>,
) -> bool {
    let Some(p) = canvas_brush(brush, transform, state.smoothing) else {
        return false;
    };
    on_pixmap(dst, |c| {
        issue_path(c, state, path, rule, p, clear, boundary)
    })
}

// For integral device-aligned fills every edge has full or zero coverage.
// Skia's AA blitter rounds the ends of translucent spans differently from
// their interior. Avoid creating a false edge at a clipped readback tile.
fn aligned_fill(c: &sk::Canvas, path: &crate::ui::graphics::Path) -> bool {
    use crate::ui::graphics::PathSegment;
    let m = c.local_to_device_as_3x3();
    if !m.is_translate() || m.translate_x().fract() != 0. || m.translate_y().fract() != 0. {
        return false;
    }
    let on_grid = |p: crate::ui::graphics::Point| p.x.fract() == 0. && p.y.fract() == 0.;
    let axis =
        |p: crate::ui::graphics::Point, q: crate::ui::graphics::Point| p.x == q.x || p.y == q.y;
    let mut start = crate::ui::graphics::Point::default();
    let mut last = start;
    for segment in crate::ui::graphics::Path::segments(&path.native()) {
        match segment {
            PathSegment::MoveTo(p) if on_grid(p) && axis(last, start) => {
                start = p;
                last = p;
            }
            PathSegment::LineTo(p) if on_grid(p) && axis(last, p) => last = p,
            PathSegment::Close if axis(last, start) => last = start,
            _ => return false,
        }
    }
    axis(last, start)
}

fn issue_path(
    c: &sk::Canvas,
    state: &canvas::State,
    path: &crate::ui::graphics::Path,
    rule: crate::ui::graphics::FillRule,
    mut p: sk::Paint,
    clear: bool,
    boundary: Option<primitives::Boundary>,
) {
    for (path, rule) in &state.clip_paths {
        let Some(path) = path else { return };
        c.clip_path(&device_path(path, *rule, Matrix::identity()), None, true);
    }
    let shape = if let Some(primitives::Boundary::Circle([x, y], r)) = boundary {
        sk::Path::circle((x, y), r, None)
    } else {
        device_path(path, rule, Matrix::identity())
    };
    if clear {
        p.set_blend_mode(sk::BlendMode::Clear);
        c.draw_path(&shape, &p);
        return;
    }
    if state.composite == BlendMode::SourceOver
        && state.filters.is_empty()
        && state
            .shadow
            .is_none_or(|(_, _, ink)| paint::alpha(ink) == 0)
    {
        p.set_alpha_f(p.alpha_f() * state.alpha.clamp(0., 1.));
        if solid_disk(c, boundary, &p) {
            return;
        }
        if boundary.is_none() && p.alpha_f() < 1. {
            if aligned_fill(c, path) {
                p.set_anti_alias(false);
            } else if primitives::effects::axis_rect(path).is_some() {
                // Keep the translucent source in floating point while Skia
                // applies fractional area coverage. Quantize on restore.
                let mark = c.save_layer(
                    &sk::canvas::SaveLayerRec::default()
                        .bounds(shape.bounds())
                        .flags(sk::canvas::SaveLayerFlags::F16_COLOR_TYPE),
                );
                c.draw_path(&shape, &p);
                c.restore_to_count(mark);
                return;
            }
        }
        c.draw_path(&shape, &p);
        return;
    }
    let mut composition = sk::Paint::default();
    composition
        .set_alpha_f(state.alpha.clamp(0., 1.))
        .set_blend_mode(blend(state.composite));
    let mut chain = None;
    for fx in &state.filters {
        chain = filter(fx, 1., state.accent, chain);
    }
    if let Some((offset, r, ink)) = state.shadow {
        chain = filter(&Effect::Shadow(offset, r, ink), 1., state.accent, chain);
    }
    composition.set_image_filter(chain);
    c.save_layer(&sk::canvas::SaveLayerRec::default().paint(&composition));
    if !solid_disk(c, boundary, &p) {
        c.draw_path(&shape, &p);
    }
    c.restore();
}
#[cfg(test)]
pub(super) fn apply_filter(pix: &mut Pixmap, fx: &Effect, scale: f32, accent: u32) {
    let Some(filter) = filter(fx, scale, accent, None) else {
        return;
    };
    let Some(src) = bitmap(pix) else { return };
    on_pixmap(pix, |c| {
        let mut paint = sk::Paint::default();
        paint
            .set_image_filter(filter)
            .set_blend_mode(sk::BlendMode::Src);
        c.draw_image(src, (0., 0.), Some(&paint));
    });
}

pub(super) fn repaint_band(
    s: &mut Scene,
    cmd: &[Draw],
    area: Rect,
    st: &mut Stats,
    pixels: &mut [u32],
) -> Result<(), Error> {
    let mut result = Err(Error::Surface);
    draw(pixels, s.width as usize, area, |c| {
        result = retained::composite::render(s, cmd, c, st)
    });
    result
}
