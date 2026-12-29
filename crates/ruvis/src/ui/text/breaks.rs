use crate::ui::{ParagraphStyle, RunParagraph};
use std::borrow::Cow;
use std::prelude::rust_2021::*;
use unicode_segmentation::UnicodeSegmentation;

/// One grapheme start or the end sentinel in source and SkParagraph units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) struct Boundary {
    pub(in crate::ui) byte: usize,
    pub(in crate::ui) skia_byte: usize,
    pub(in crate::ui) units: usize,
}

/// After emergency wrapping SkParagraph can report just the final fragment as
/// the minimum width. Measure unbroken words first for overflow-wrap: normal.
pub(in crate::ui) fn layout(
    builder: &mut skia_safe::textlayout::ParagraphBuilder,
    width: f32,
    normal: bool,
) -> skia_safe::textlayout::Paragraph {
    let mut paragraph = builder.build();
    let width = if normal && width.is_finite() {
        paragraph.layout(f32::INFINITY);
        let mut min = paragraph.min_intrinsic_width();
        // SkParagraph's single-run shortcut assumes that no whitespace
        // means no soft breaks. A separate probe with a terminal break
        // exercises ICU for CJK, hyphenation and other break opportunities.
        // The probe is never drawn or used for cursor positions.
        if min > width && min == paragraph.max_intrinsic_width() {
            let mut probe = builder.add_text("\u{200b}").build();
            probe.layout(f32::INFINITY);
            min = min.min(probe.min_intrinsic_width());
        }
        width.max(min)
    } else {
        width
    };
    paragraph.layout(width);
    paragraph
}

// SkParagraph decides where lines end. Supply optional Unicode break hints for
// policies it cannot express directly. A hint never enters the editable source.
fn break_hint(style: ParagraphStyle, left: char, right: char) -> Option<char> {
    use crate::ui::{LineBreak, WordBreak};
    if left.is_whitespace() || right.is_whitespace() || left == '\u{fffc}' || right == '\u{fffc}' {
        return None;
    }
    if style.line_break == LineBreak::Anywhere
        || (style.word_break == WordBreak::BreakAll
            && left.is_alphanumeric()
            && right.is_alphanumeric())
    {
        return Some('\u{200b}');
    }
    let cjk = |c| {
        matches!(c,
            '\u{3040}'..='\u{30ff}'
            | '\u{3100}'..='\u{312f}'
            | '\u{31a0}'..='\u{31bf}'
            | '\u{3400}'..='\u{9fff}'
            | '\u{ac00}'..='\u{d7af}'
            | '\u{f900}'..='\u{faff}'
            | '\u{20000}'..='\u{323af}')
    };
    (style.word_break == WordBreak::KeepAll && cjk(left) && cjk(right)).then_some('\u{2060}')
}

/// Add optional opportunities and map grapheme boundaries. Inline objects are
/// represented by one U+FFFC, as in ParagraphBuilder::add_placeholder.
pub(in crate::ui) fn prepare(input: &str, style: ParagraphStyle) -> (Cow<'_, str>, Vec<Boundary>) {
    use crate::ui::{LineBreak, WordBreak};
    if style.line_break != LineBreak::Anywhere && style.word_break == WordBreak::Normal {
        return (Cow::Borrowed(input), Vec::new());
    }
    mapped(input, false, |_| style)
}

/// Apply run overrides at each grapheme's source offset. Span ends count UTF-8
/// bytes across all hard lines, while the result is relative to this input.
pub(in crate::ui) fn prepare_spans<'a>(
    input: &'a str,
    style: ParagraphStyle,
    base: usize,
    ends: &[usize],
    spans: &[RunParagraph],
) -> (Cow<'a, str>, Vec<Boundary>) {
    if !spans.iter().any(|s| s.paragraph.is_some()) {
        return prepare(input, style);
    }
    mapped(input, false, |byte| {
        let i = ends.partition_point(|&e| e <= base + byte);
        spans.get(i).and_then(|s| s.paragraph).unwrap_or(style)
    })
}

/// Translate a SkParagraph UTF-8 offset to source bytes. An empty map is identity.
/// Synthetic hint bytes snap to the following source grapheme.
pub(in crate::ui) fn source_byte(map: &[Boundary], skia_byte: usize) -> usize {
    let Some(last) = map.last() else {
        return skia_byte;
    };
    let i = map.partition_point(|b| b.skia_byte <= skia_byte);
    if i == map.len() {
        return last.byte;
    }
    let previous = map[i - 1];
    (previous.byte + skia_byte - previous.skia_byte).min(map[i].byte)
}

/// The inverse map for a source byte. Boundaries after a hint point to the text.
pub(in crate::ui) fn skia_byte(map: &[Boundary], byte: usize) -> usize {
    let Some(last) = map.last() else {
        return byte;
    };
    let i = map.partition_point(|b| b.byte <= byte);
    if i == map.len() {
        return last.skia_byte;
    }
    let previous = map[i - 1];
    previous.skia_byte + byte - previous.byte
}

/// Document hit tests also need the UTF-16 column on the unmodified path.
#[cfg(feature = "authoring")]
pub(in crate::ui) fn with_boundaries(
    input: &str,
    style: ParagraphStyle,
) -> (Cow<'_, str>, Vec<Boundary>) {
    mapped(input, true, |_| style)
}

fn mapped(
    input: &str,
    full: bool,
    mut style_at: impl FnMut(usize) -> ParagraphStyle,
) -> (Cow<'_, str>, Vec<Boundary>) {
    let mut text = Cow::Borrowed(input);
    let mut boundaries = Vec::new();
    let mut previous: Option<char> = None;
    let mut utf8 = 0;
    let mut units = 0;
    for (byte, grapheme) in input.grapheme_indices(true) {
        let first = grapheme.chars().next();
        if let Some(hint) = previous
            .zip(first)
            .and_then(|(a, b)| break_hint(style_at(byte), a, b))
        {
            if matches!(text, Cow::Borrowed(_)) {
                // The common no-op case keeps the borrowed string and an empty map.
                // Populate the unmodified prefix only once a hint is actually needed.
                if !full {
                    let mut column = 0;
                    for (offset, g) in input[..byte].grapheme_indices(true) {
                        boundaries.push(Boundary {
                            byte: offset,
                            skia_byte: offset,
                            units: column,
                        });
                        column += g.encode_utf16().count();
                    }
                }
                let mut expanded = String::with_capacity(input.len());
                expanded.push_str(&input[..byte]);
                text = Cow::Owned(expanded);
            }
            text.to_mut().push(hint);
            utf8 += hint.len_utf8();
            units += hint.len_utf16();
        }
        if let Cow::Owned(t) = &mut text {
            t.push_str(grapheme);
        }
        if full || matches!(text, Cow::Owned(_)) {
            boundaries.push(Boundary {
                byte,
                skia_byte: utf8,
                units,
            });
        }
        utf8 += grapheme.len();
        units += grapheme.encode_utf16().count();
        previous = first;
    }
    if full || matches!(text, Cow::Owned(_)) {
        boundaries.push(Boundary {
            byte: input.len(),
            skia_byte: utf8,
            units,
        });
    }
    (text, boundaries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{LineBreak, WordBreak};

    #[test]
    fn ordinary_text_borrows_an_identity_map() {
        let source = "a\u{301}猫🦋";
        let (text, map) = prepare(source, ParagraphStyle::default());
        assert!(matches!(text, Cow::Borrowed(_)));
        assert!(map.is_empty());
        for byte in 0..=source.len() {
            assert_eq!(source_byte(&map, byte), byte);
            assert_eq!(skia_byte(&map, byte), byte);
        }
    }

    #[test]
    fn hints_preserve_graphemes_and_object_positions() {
        let source = "a\u{301}猫🦋\u{fffc}xy";
        let style = ParagraphStyle {
            line_break: LineBreak::Anywhere,
            ..Default::default()
        };
        let (text, map) = prepare(source, style);
        assert_eq!(text, "a\u{301}\u{200b}猫\u{200b}🦋\u{fffc}x\u{200b}y");
        for byte in 0..=source.len() {
            assert_eq!(source_byte(&map, skia_byte(&map, byte)), byte);
        }
        for item in &map {
            assert_eq!(item.units, text[..item.skia_byte].encode_utf16().count());
        }
        let hint = text.find('\u{200b}').unwrap();
        for i in hint..hint + 3 {
            assert_eq!(source_byte(&map, i), "a\u{301}".len());
        }
    }

    #[test]
    fn optional_hints_respect_word_and_line_policies() {
        let mut style = ParagraphStyle {
            word_break: WordBreak::KeepAll,
            ..Default::default()
        };
        assert_eq!(prepare("汉字 ab", style).0, "汉\u{2060}字 ab");
        style.line_break = LineBreak::Anywhere;
        assert_eq!(prepare("汉字 ab", style).0, "汉\u{200b}字 a\u{200b}b");
        style.word_break = WordBreak::BreakAll;
        style.line_break = LineBreak::Normal;
        assert_eq!(prepare("ab cd", style).0, "a\u{200b}b c\u{200b}d");
    }

    #[test]
    fn per_run_hints_skip_empty_spans_and_use_global_source_offsets() {
        let custom = RunParagraph {
            paragraph: Some(ParagraphStyle {
                word_break: WordBreak::BreakAll,
                ..Default::default()
            }),
            language: None,
        };
        let spans = [
            RunParagraph::default(),
            RunParagraph::default(),
            custom,
            RunParagraph::default(),
        ];
        let (text, map) = prepare_spans(
            "ab猫cd",
            ParagraphStyle::default(),
            7,
            &[9, 9, 13, 14],
            &spans,
        );
        assert_eq!(text, "ab\u{200b}猫\u{200b}cd");
        assert_eq!(source_byte(&map, skia_byte(&map, 6)), 6);
    }
}
