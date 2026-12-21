# Inline layout and advanced typography

Hosts provide computed values and logical nodes. Scene owns identity, focus and edit history. Only the temporary Taffy box tree and constraints change during layout. Restore logical ancestry before collection. Both measurement and painting use Parley.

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

Call `set_inline_context(parent, Some(spec))` with the resolved font stack, size, weight, line height, alignment and wrapping policy. Pass `None` to restore the declared layout algorithm. `font_strut(&spec)` measures the baseline and height in logical pixels. Each line takes independent maxima above and below the baseline, including the parent strut. After layout, `inline_lines(parent)` reports top, baseline, width and height relative to the content box.

Children retain their internal layout. Empty atomic boxes use the bottom margin edge. Nested inline contexts use the last line baseline. Override a baseline relative to the border top with `set_inline_baseline`. Auto-sized text leaves without horizontal padding or borders break into the remaining width. Fixed-size labels and children with explicit baselines are atomic. Absolutely positioned children consume no line space.

Toggle a wrapper with `set_display_contents`. Flatten inner wrappers first, restore ownership in reverse order and skip the wrapper box during collection. Exclude roots, editors and virtual list hosts. For container sizing, pass `Inline` or `Both` to `set_size_containment`. Measure empty containers under parent constraints, restore children and constrain isolated axes. Siblings share a solve. Resolve outer isolation first and nested lines from the inside out.

Call `set_run_styles` after `set_text_runs`. Supply one entry per run or an empty vector to clear. Reapply attributes when replacing runs. `ParagraphStyle` passes word spacing, breaking and emergency wrapping to Parley. Soft breaks require `wrap`. Use `clear_paragraph_style` for legacy emergency wrapping. Editors share node-level letter spacing, OpenType features, variation axes and word spacing. `set_editor_colors` controls caret, highlight and selected foreground independently of undo history.

## Boundaries and checks

Atomic items follow horizontal source order. Parley handles bidi within individual labels. Cross-control bidi reordering, vertical writing, combined float and inline contexts and browser-specific minimum intrinsic widths remain outside the verified scope. Hosts own tag and selector mapping. A multiline label still reports one bounding box.

Run `cargo test --locked -p ruvis --features ui --test inline`. Compare baselines, advances and pixels separately with matching platform fonts. Keep unbound host properties separate from successful native checks.

## Reproducible comparisons

- Use Times New Roman at 16px on Windows. With 96 available pixels, three empty boxes of height 32 and widths 48, 60 and 40 start at 0, 36 and 72. Compare Ruvue's `tools/css-compat/atomic.py`. Reducing the first width to 36 fits two boxes on the first line.
- In `tools/css-compat/container_boxes.py`, a 320px border box with 8px padding and 2px border per side has 300px of content. An absolute container around a 180 × 48 child changes from 180 × 48 to 0 × 48 under inline containment while the child keeps its size.
- Build with `cargo test --locked -p ruvis --features desktop,gles --test inline --no-run`. Place the executable beside trusted ANGLE libraries in an isolated directory. Pass `--ignored --nocapture angle_inline_runs` to verify the adapter, line tops and three full pixel comparisons against software before styling, after application and after clearing.
