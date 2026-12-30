use super::{FontContext, Shaping, TextRun};
use skia_safe::{self as sk, textlayout as tl};
use std::prelude::rust_2021::*;

// HarfBuzz can return a mark separately with the full bounds of its
// grapheme. Merge its origin with the base before computing caret advances.
pub(super) struct Graphemes(Vec<usize>);
impl Graphemes {
    pub(super) fn new(text: &str) -> Self {
        use unicode_segmentation::UnicodeSegmentation;
        Self(if text.is_ascii() {
            Vec::new()
        } else {
            text.grapheme_indices(true)
                .map(|(i, _)| i)
                .chain([text.len()])
                .collect()
        })
    }
    fn floor(&self, i: usize) -> usize {
        if self.0.is_empty() {
            i
        } else {
            self.0[self.0.partition_point(|&v| v <= i) - 1]
        }
    }
    pub(super) fn ceil(&self, i: usize) -> usize {
        self.0
            .get(self.0.partition_point(|&v| v < i))
            .copied()
            .unwrap_or(i)
    }
}

pub(super) struct Glyph {
    pub index: usize,
    pub id: u16,
    pub x: f32,
    pub y: f32,
}
pub(super) struct Run {
    pub font: sk::Font,
    pub glyphs: Vec<Glyph>,
}
#[derive(Default)]
pub(super) struct Row {
    pub runs: Vec<Run>,
    pub end: usize,
    pub hanging: f32,
    pub width: f32,
    pub height: f32,
}

// SkParagraph owns fallback, shaping, bidirectional ordering and breaking.
// Keep only values owned by Rust beyond the lifetime of a visitor callback.
pub(super) fn rows(
    layout: &mut tl::Paragraph,
    part: &str,
    rtl: bool,
    graphemes: &Graphemes,
) -> Vec<Row> {
    let mut rows: Vec<Row> = (0..layout.line_number()).map(|_| Row::default()).collect();
    layout.visit(|i, v| {
        let Some(v) = v else { return };
        let Some(row) = rows.get_mut(i) else { return };
        let origin = v.origin();
        let glyphs = v
            .glyphs()
            .iter()
            .zip(v.positions())
            .zip(v.utf8_starts())
            .map(|((&id, pos), &start)| Glyph {
                index: graphemes.floor(start as usize),
                id,
                x: origin.x + pos.x,
                y: pos.y,
            })
            .collect();
        row.runs.push(Run {
            font: v.font().clone(),
            glyphs,
        });
    });
    for (i, (row, metrics)) in rows.iter_mut().zip(layout.get_line_metrics()).enumerate() {
        let full = layout.get_actual_text_range(i, true);
        let visible = layout.get_actual_text_range(i, false);
        row.end = full.end;
        // SkParagraph omits trailing whitespace from visit(). Preserve its
        // cluster geometry for the editor, also for all-whitespace lines.
        let mut cursor = visible.end.max(full.start);
        let visible_runs = row.runs.len();
        while cursor < full.end {
            let Some(c) = layout.get_glyph_cluster_at(cursor) else {
                break;
            };
            if c.text_range.end <= cursor {
                break;
            }
            let font = layout.get_font_at(cursor);
            let ch = part
                .get(cursor..)
                .and_then(|s| s.chars().next())
                .unwrap_or(' ');
            let glyph = Glyph {
                index: cursor,
                id: font.unichar_to_glyph(ch as i32),
                x: c.bounds.left,
                y: 0.,
            };
            if row.runs.len() > visible_runs
                && let Some(last) = row.runs.last_mut()
                && last.font == font
            {
                last.glyphs.push(glyph);
            } else {
                row.runs.push(Run {
                    font,
                    glyphs: std::vec![glyph],
                });
            }
            row.hanging += c.bounds.width();
            cursor = c.text_range.end;
        }
        if rtl && row.runs.len() > visible_runs {
            let trailing = &mut row.runs[visible_runs..];
            trailing.reverse();
            for run in trailing {
                run.glyphs.reverse();
            }
            row.runs.rotate_left(visible_runs);
        }
        row.width = metrics.width as f32;
        row.height = metrics.height as f32;
    }
    if rows.is_empty() {
        rows.push(Row {
            height: layout.height(),
            ..Default::default()
        });
    }
    rows
}

pub(super) struct Styles<'a> {
    pub context: &'a FontContext,
    pub names: &'a [String],
    pub shape: Option<&'a Shaping>,
    pub optical: bool,
    pub scale: f32,
}
impl Styles<'_> {
    #[cfg(windows)]
    pub(super) fn strut_font(&self, size: f32, weight: u16) -> Option<sk::Font> {
        let style = self.style(size, weight, None, false);
        self.context
            .collection()
            .find_typefaces_with_font_arguments(
                self.names,
                style.font_style(),
                style.font_arguments(),
            )
            .into_iter()
            .find(|face| face.unichar_to_glyph(' ' as i32) != 0)
            .map(|face| sk::Font::new(face, size))
    }

    fn style(&self, size: f32, weight: u16, span: Option<usize>, italic: bool) -> tl::TextStyle {
        use sk::font_style::{Slant, Width};
        let t = self.shape;
        let mut ts = tl::TextStyle::new();
        let families = span
            .and_then(|i| t?.spans.get(i))
            .filter(|s| !s.families.is_empty())
            .map(|s| self.context.families(&s.families));
        let names = families.as_deref().unwrap_or(self.names);
        let fs = sk::FontStyle::new(
            i32::from(weight).into(),
            Width::NORMAL,
            if italic {
                Slant::Italic
            } else {
                Slant::Upright
            },
        );
        #[cfg(windows)]
        let fs = self.context.resolved_style(names, fs);
        ts.set_font_families(names)
            .set_font_size(size)
            .set_font_style(fs)
            .set_subpixel(true);
        let local = span.and_then(|i| t?.breaks.get(i));
        let language = local
            .and_then(|s| s.language.as_deref())
            .or_else(|| t?.language.as_ref().map(|l| l.as_str()));
        // DirectWrite needs a locale to disambiguate shared Han characters.
        // Keep the requested family cascade and explicit span/paragraph tags.
        #[cfg(windows)]
        let language = language.or(self.context.ui_language);
        if let Some(p) = local.and_then(|s| s.paragraph).or_else(|| t?.paragraph) {
            use crate::ui::LineBreak;
            let lb = match p.line_break {
                LineBreak::Loose => "loose",
                LineBreak::Strict => "strict",
                _ => "normal",
            };
            let tag = language.unwrap_or("und");
            if tag.contains("-u-") {
                ts.set_locale(tag);
            } else {
                ts.set_locale(std::format!("{tag}-u-lb-{lb}"));
            }
        } else if let Some(tag) = language {
            ts.set_locale(tag);
        }

        let spec = span
            .and_then(|i| t?.per_run.get(i))
            .or_else(|| t.map(|s| &s.typography));
        let mut coords = Vec::new();
        use sk::font_arguments::{VariationPosition, variation_position::Coordinate};
        if let Some(spec) = spec {
            ts.set_letter_spacing(spec.letter_spacing * self.scale);
            for (tag, v) in &spec.features {
                if let Ok(tag) = std::str::from_utf8(tag) {
                    ts.add_font_feature(tag, i32::from(*v));
                }
            }
            coords.extend(spec.variations.iter().map(|(tag, value)| Coordinate {
                axis: u32::from_be_bytes(*tag).into(),
                value: *value,
            }));
        }
        if self.optical
            && !coords
                .iter()
                .any(|c| c.axis == u32::from_be_bytes(*b"opsz").into())
        {
            coords.push(Coordinate {
                axis: u32::from_be_bytes(*b"opsz").into(),
                value: size,
            });
        }
        if !coords.is_empty() {
            ts.set_font_arguments(&sk::FontArguments::default().set_variation_design_position(
                VariationPosition {
                    coordinates: &coords,
                },
            ));
        }
        ts
    }

    // SkParagraph word spacing is applied once per internal word boundary.
    // CSS also spaces preserved separators at the edges of inline boxes.
    fn add(
        &self,
        b: &mut tl::ParagraphBuilder,
        text: &str,
        style: &tl::TextStyle,
        index: Option<usize>,
    ) {
        if text.is_empty() {
            return;
        }
        let spacing = self
            .shape
            .and_then(|t| {
                index
                    .and_then(|i| t.breaks.get(i)?.paragraph)
                    .or(t.paragraph)
            })
            .map_or(0., |p| p.word_spacing * self.scale);
        b.push_style(style);
        if spacing != 0. && text.contains([' ', '\u{a0}']) {
            let mut separator = style.clone();
            separator.set_letter_spacing(style.letter_spacing() + spacing);
            let mut start = 0;
            for (at, word) in text.match_indices([' ', '\u{a0}']) {
                if at > start {
                    b.add_text(&text[start..at]);
                }
                b.push_style(&separator);
                b.add_text(word);
                b.pop();
                start = at + word.len();
            }
            if start < text.len() {
                b.add_text(&text[start..]);
            }
        } else {
            b.add_text(text);
        }
        b.pop();
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paragraph(
        &self,
        part: &str,
        size: f32,
        weight: u16,
        base: usize,
        ends: &[usize],
        runs: &[TextRun],
        map: &[super::breaks::Boundary],
        width: Option<f32>,
        ellipsis: bool,
    ) -> (tl::Paragraph, bool) {
        let rtl = match self.shape.and_then(|s| s.direction) {
            Some(taffy::Direction::Ltr) => false,
            Some(taffy::Direction::Rtl) => true,
            None => unicode_bidi::get_base_direction(part) == unicode_bidi::Direction::Rtl,
        };
        let mut ps = tl::ParagraphStyle::new();
        if ellipsis {
            ps.set_max_lines(1).set_ellipsis("…");
        }
        let default = self.style(size, weight, None, false);
        ps.set_text_style(&default)
            .turn_hinting_off()
            .set_apply_rounding_hack(false)
            .set_text_align(tl::TextAlign::Left)
            .set_text_direction(if rtl {
                tl::TextDirection::RTL
            } else {
                tl::TextDirection::LTR
            });
        let mut b = tl::ParagraphBuilder::new(&ps, self.context.collection());
        let mut start = 0;
        for (i, span) in runs
            .iter()
            .enumerate()
            .skip(ends.partition_point(|&end| end <= base))
        {
            if start >= part.len() {
                break;
            }
            let end = super::breaks::skia_byte(map, ends[i] - base).min(part.len());
            if end <= start || !part.is_char_boundary(end) {
                continue;
            }
            self.add(
                &mut b,
                &part[start..end],
                &self.style(span.size, span.weight, Some(i), span.italic),
                Some(i),
            );
            start = end;
        }
        self.add(&mut b, &part[start..], &default, None);
        let normal = self.shape.is_some_and(|t| {
            t.paragraph
                .is_some_and(|p| p.overflow_wrap == crate::ui::OverflowWrap::Normal)
                && t.breaks.iter().all(|span| {
                    span.paragraph
                        .is_none_or(|p| p.overflow_wrap == crate::ui::OverflowWrap::Normal)
                })
        });
        let layout =
            super::breaks::layout(&mut b, width.unwrap_or(f32::INFINITY), normal && !ellipsis);
        (layout, rtl)
    }
}

#[cfg(all(windows, test))]
#[test]
fn fallback_locale_preserves_explicit_paragraph_and_run_languages() {
    use super::super::{Language, LineBreak, ParagraphStyle, RunParagraph};
    let mut fonts = super::FontSystem::new();
    fonts.context.ui_language = Some("zh-CN");
    let names = fonts.context.families(&[]);
    let locale = |shape: &Shaping, index| {
        Styles {
            context: &fonts.context,
            names: &names,
            shape: Some(shape),
            optical: false,
            scale: 1.,
        }
        .style(14., 400, index, false)
        .locale()
        .to_owned()
    };
    let mut shape = Shaping::default();
    assert_eq!(locale(&shape, None), "zh-CN");
    shape.paragraph = Some(ParagraphStyle {
        line_break: LineBreak::Normal,
        ..Default::default()
    });
    assert_eq!(locale(&shape, None), "zh-CN-u-lb-normal");
    shape.breaks.push(RunParagraph {
        language: Some("ko".into()),
        paragraph: None,
    });
    for tag in ["ja", "zh-Hant", "und"] {
        shape.language = Some(Language::parse(tag).unwrap());
        assert_eq!(locale(&shape, None), std::format!("{tag}-u-lb-normal"));
        assert_eq!(locale(&shape, Some(0)), "ko-u-lb-normal");
    }
}
