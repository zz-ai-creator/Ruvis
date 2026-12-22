# Typography and editor geometry

Resolve runs and paragraphs first, derive line and input geometry, then validate accessibility, atlas composition and cache bounds. Ruvue owns cascade and binding. Probe run-typography, inline-direction, text-language and editor-selectable at revision 1. Keep existing performance gates. Verify OS candidate windows, screen readers and additional drivers separately.

## P0-1 Shaping

Call set_text_runs before set_run_styles and set_run_typography. Both arrays follow source order including empty slots. Supply family, background and decorations in the first and resolved spacing, features and axes in the second. Clear with an empty array and reapply after replacing runs. Measurement, wrapped fragments and float exclusions share byte ranges.

## P0-2 Inline direction

set_inline_direction accepts Auto, Ltr and Rtl. Represent atomic boxes with U+FFFC and reorder fragments per line using Unicode levels. Preserve margins, handles and keyboard order. Parley shapes each fragment. Unset keeps source order. The starting level represents a fragment. Mixed levels across leaves, explicit isolates and overrides remain limited.

## P0-3 Breaks

set_text_language passes a language tag to Parley. set_paragraph_style supplies word spacing, word breaks, emergency wrapping and punctuation strictness. Enable wrap on labels. Multiline fields use their available width. Dictionaries and fonts depend on the build and platform.

## P0-4 Selection

Use set_selectable for labels and set_editor_selectable for fields. Disabling ranges collapses at the active end and blocks extension, drag selection and Select All while retaining caret motion and editing. Read-only controls writes separately. Selection policy offers no confidentiality.

## P0-5 IME

Prefer the downstream insertion point at a soft wrap. After paint, ime_anchor returns the visible transformed and scrolled caret rectangle in physical client pixels or None. caret_area retains a clamped fallback. Browser hosts map canvas coordinates to the viewport.

## P0-6 Accessibility

editor_lines exposes committed UTF-8 ranges, with hard breaks on the preceding row. AccessKit uses a TextRun per visual row and maps both endpoints to local extended graphemes. Character geometry requires complete row coverage. Exclude passwords and provisional text.

## P0-7 Compositing

Software and GPU atlas uploads combine coverage and foreground alpha before premultiplication. Avoid opaque LCD assumptions on transparent targets. Editors can still upload software layers. Check actual renderer and exact pixel output independently.

## P0-8 Documents

Document::layout_window bounds retained paragraph shapes by viewport and overscan. Repaint tiles for returned rebuilt indices and handle scroll displacement separately. cached_text counts retained shapes and their source bytes. Editor mask traversal clips actual strike rows before visiting pixels. Multiline fields use complete layout by default. See [windowed layout](editor-runtime.md) for opt-in virtualization and long-paragraph limitations.

```sh
cargo test --locked -p ruvis --features desktop,gles --test inline --test authoring --test edit --test text_runs
cargo test --locked -p ruvis --features desktop --lib multiline_ranges_use_row_local_graphemes
cargo test --locked -p ruvis --features desktop,gles --test inline -- --ignored --test-threads=1 --nocapture
```
