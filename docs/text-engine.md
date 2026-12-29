# Text engine and document editing

The Scene owns input, layout and painting. The optional authoring Document owns styled paragraphs for custom editors. It does not replace the storage of text_area. Keep UTF-8 offsets, grapheme navigation, physical device positions and accessibility character indices separate.

## Implementation sequence and checks

1. **Direction.** Set the parent inline direction, then use set_inline_bidi on each atomic child. Isolate supports Auto. Override and IsolateOverride require explicit directions. Resolve scopes during visual ordering only. Preserve strings, tab order and child identity. This does not override individual glyph order inside a leaf or unify selection across independent controls.
2. **Line breaking.** set_run_paragraphs takes one RunParagraph per source run including empty runs. Empty vectors restore inheritance. Invalid languages or nonfinite word spacing fail before mutation. Use Skia Paragraph language and line breaking with per-run overrides. A soft hyphen emits the current font’s hyphen only at a taken line break and keeps its source range. This does not infer dictionary hyphenation or backtrack for hyphen width.
3. **Rich edits.** Enable authoring and call set_history_limit before editing. Replacement, formatting, style_paragraphs and object insertion record inverse paragraph ranges, preserving object IDs and dropping layouts. Zero disables history. The limit counts operations, not bytes. A new edit discards redo.
4. **Scale.** position_at_byte and byte_offset index LF-joined text lazily with one Fenwick sum per 64 paragraphs. Equal-count edits update affected sums. Structural changes rebuild on next lookup. A uniform run without history edits its String in place. layout_window limits shaped paragraphs to viewport plus overscan. One very long paragraph still reshapes in full.
5. **Interaction.** Double click selects a Unicode word boundary segment and triple click a hard paragraph. Passwords select all. Respect selectable state and consumed gestures. The host extends on pointer motion. A captured edge hold schedules further movement using elapsed time, until release, loss of focus or a boundary.
6. **Input and accessibility.** Use the mapped, clipped physical caret rectangle for desktop IME, falling back to the caret area when available. Supply missing trailing LF geometry to AccessKit as a zero-width character. Validate multiline ranges, composition and protected content separately. Real OS candidate placement and screen reader speech require manual verification.
7. **Rendering.** Layout and editing share metrics and glyph positions from Skia Paragraph. Skia draws on the target surface. Check selections, IME composition, opacity, transforms and clipping separately.
8. **Acceptance.** Run the commands below, plus the unchanged L3 matrix. Compare each accelerated renderer with software on the same platform. Keep diagnostics outside timed samples. The Ruvue fixture checks three directional scopes, language and wrapping in both Rust hosts. The adjacent checkbox focus ring remains a separate 19-pixel difference.

Follow the [browser setup](web-settings.md) to activate Emscripten for the Skia CPU check. On Windows, run the native example without an argument for CPU or supply a decimal DXGI LUID for [Vulkan](skia-gpu.md).

```sh
cargo test --release -p ruvis --features authoring --test authoring hundred_thousand -- --ignored --nocapture
cargo run --release -p ruvis --features skia-gpu,large-editor --example editor_matrix
cargo run --release -p ruvis --features skia-gpu,large-editor --example editor_matrix -- <adapter-luid>
python tools/editor_matrix.py <chrome-path>
```

## Release measurements

> **Historical results.** The figures below refer to the original builds. Current checks use [desktop Skia CPU or Vulkan](skia-gpu.md) and [browser Skia CPU](web-settings.md).

Windows x64, ANGLE D3D11, Chrome 159.0.8154.108. Compare c1bb661 and 19a015e using editor_matrix, 640×320, 12 lines, moving a collapsed caret. Median of three runs per percentile, alternating order, 10 warm-up and 100 measured frames. Times cover submission, excluding diagnostic readback and display latency. Browser and desktop have separate font environments.

| Backend | P0 P50 / P90 (ms) | P1 P50 / P90 (ms) |
|---|---:|---:|
| Windows CPU | 8.263 / 8.457 | 6.784 / 7.157 |
| Intel UHD D3D11 | 8.345 / 9.057 | 0.258 / 0.279 |
| RTX 3060 Laptop D3D11 | 7.974 / 8.628 | 0.409 / 0.529 |
| WebGL2 Intel D3D11 | 12.2 / 13.1 | 0.5 / 0.5 |

The 100-frame reported texture upload fell from 149,160 bytes on each desktop GPU and 145,288 in WebGL2 to zero after warm-up. Initial atlas upload on desktop was 9,724 bytes. Three caret positions and one selection matched software in separate checks. This does not establish the same speed for selection, typing or composition.

Six paired document runs, 100,000 paragraphs with one million ASCII digits, 40 visible and 1,000 successive insertions in the middle paragraph. One layout rebuilt per edit. Median within-run P50/P90/P99 in microseconds changed from 68.75/130.50/141.60 to 67.70/119.80/133.35. History disabled. Timing varies across runs. Do not extrapolate to end-to-end application latency.

[Windowed multiline editing](editor-runtime.md)
