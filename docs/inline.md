# Inline layout and advanced typography

Hosts provide computed values and logical nodes. Scene owns identity, focus and edit history. Only the temporary Taffy box tree and constraints change during layout. Restore logical ancestry before collection. Both measurement and painting use Skia Paragraph.

## Implementation and checks

1. Key measurements by word spacing, word breaking and overflow wrapping. Compare long words and mixed scripts.
2. Apply family, background and decoration to byte ranges. Split fills across lines and check removal.
3. Share editor metrics across text, hints, selection and pointer placement. Keep undo history across style changes.
4. Flatten transparent layout wrappers temporarily. Check handle, ancestry, focus and selection across toggles.
5. Resolve isolated axes with empty contents before laying out descendants. Compare shrink-wrapped and fixed sizes.
6. Form horizontal lines from available space and expose line boxes.
7. Use parent font ascent, descent and leading for the strut. Check empty atomic boxes and baseline alignment.
8. Mix labels and independent controls. Verify hit testing, keyboard order and scaling across lines.

Run targeted, L3 and host checks. Track native results, template mapping and pixel comparisons separately.

## Public interfaces

For an auto-sized text leaf in a horizontal line, `set_inline_text_box(child, true)` places the top and bottom edges at the font ascent and descent plus padding and border. Leading still contributes to the line height. Start and end padding belong to the first and last fragments. Layout reports their union. Explicit sizes and baseline overrides retain atomic layout. Pass `false` to turn off this behavior.

Call `set_inline_context(parent, Some(spec))` with the resolved font stack, size, weight, line height, alignment and wrapping policy. Pass `None` to restore the declared layout algorithm. `font_strut(&spec)` measures the baseline and height in logical pixels. Each line takes independent maxima above and below the baseline, including the parent strut. After layout, `inline_lines(parent)` reports top, baseline, width and height relative to the content box.

Children retain their internal layout. Empty atomic boxes use the bottom margin edge. Nested inline contexts use the last line baseline. Override a baseline relative to the border top with `set_inline_baseline`. Auto-sized text leaves without horizontal padding or borders break into the remaining width. Fixed-size labels and children with explicit baselines are atomic. Absolutely positioned children consume no line space.

A flex item aligned to the row baseline supplies the baseline for a single-line flex container. Otherwise the first in-flow item supplies it. The offset includes the placement of nested flex items. Text labels use their first shaped baseline.

Toggle a wrapper with `set_display_contents`. Flatten inner wrappers first, restore ownership in reverse order and skip the wrapper box during collection. Exclude roots, editors and virtual list hosts. For container sizing, pass `Inline` or `Both` to `set_size_containment`. Measure empty containers under parent constraints, restore children and constrain isolated axes. Siblings share a solve. Resolve outer isolation first and nested lines from the inside out.

Call `set_run_styles` after `set_text_runs`. Supply one entry per run or an empty vector to clear. Reapply attributes when replacing runs. `ParagraphStyle` passes word spacing, breaking and emergency wrapping to Skia Paragraph. Soft breaks require `wrap`. Use `clear_paragraph_style` for legacy emergency wrapping. Editors share node-level letter spacing, OpenType features, variation axes and word spacing. `set_editor_colors` controls caret, highlight and selected foreground independently of undo history.

## Boundaries and checks

[Typography and editor geometry](text-editor.md)

Run `cargo test --locked -p ruvis --features ui --test inline`. Compare baselines, advances and pixels separately with matching platform fonts. Keep unbound host properties separate from successful native checks.

## Reproducible comparisons

- Use Times New Roman at 16px on Windows. With 96 available pixels, three empty boxes of height 32 and widths 48, 60 and 40 start at 0, 36 and 72. Compare Ruvue's `tools/css-compat/atomic.py`. Reducing the first width to 36 fits two boxes on the first line.
- In `tools/css-compat/container_boxes.py`, a 320px border box with 8px padding and 2px border per side has 300px of content. An absolute container around a 180 × 48 child changes from 180 × 48 to 0 × 48 under inline containment while the child keeps its size.
- On Windows with a [Vulkan driver](skia-gpu.md), run `cargo test --locked -p ruvis --features skia-gpu --test inline skia_gpu_inline_runs -- --ignored --nocapture --test-threads=1`. Compare the adapter, line tops and pixels before styling, after application and after clearing.

## Text with a leading image

Use `Scene::set_inline_prefix(label, Some(image), [width, height])` on a noneditable
`Visual::Text` leaf. Supply positive finite dimensions in logical pixels. The image
occupies the top left of the content box. Wrapped lines use the remaining width
until they clear the image. The default paragraph keeps a long word intact and
moves it below the image when needed. Explicit paragraph rules take precedence.
The leaf clips overflow. The prefix shares the label's hit target and accessibility
node and adds no characters to the source string.

For a density pair, call
`set_inline_prefix_sources(label, Some([one, two]), [width, height])`.
Rendering uses the first image through scale 1 and the second above scale 1.
A scale change through `Scene::resize` refreshes the choice without a new
binding. Both sources share the same logical size. Bitmap pairs use bilinear
filtering. The single-image setter keeps nearest-neighbor sampling.

Call `set_inline_prefix(label, None, [0., 0.])` when the image should disappear,
including when the host suppresses a fallback for empty text. Replacing the text
with a different visual kind clears the prefix. Text updates alone retain the image.
The prefix uses physical left placement. Windows labels with prefix bitmaps over
4096 device pixels of area use the pixmap path for the combined content.
