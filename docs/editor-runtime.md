# Editor runtime and viewport layout

Keep the committed UTF-8 model authoritative. Derive a display slice and visible layout without changing document content. The opt-in window contract must preserve global byte positions and selection direction.

## Choosing a build

- `ui-core` and `window` support static text, hit testing and selection. Add `clipboard` for the system clipboard.
- A host referencing field APIs needs `text-input` even for a template without fields. The `ui`, `desktop` and `skia-gpu` presets include it. Migrate lean hosts to `window,text-input` or just `text-input` offscreen.
- Existing users of `set_editor_window` must add `large-editor`. This includes ordinary fields. Enable viewport layout separately per multiline field.
- Manifest capabilities describe the available source API. Check selected features when generating a host. At runtime use `editor` and `editor-window` in `ui::CAPABILITIES`. Another dependency can enable a feature in the same build graph. Inspect it with `cargo tree -e features -i ruvis`.

## Implementation and verification

1. Share text boundary checks and shaping primitives between labels, authoring documents and fields.
2. Borrow ordinary content. Materialize only the viewport around composition when possible. Keep protected content masked.
3. Index line breaks and invalidate changed ranges. Test replacement, undo and reset.
4. Select a multiline window with overscan. Compare positions and pixels to complete layout.
5. For long paragraphs, restart only at safe measured line boundaries. Preserve grapheme clusters and retain context when a split cannot be proven safe.
6. Use global offsets for selection, IME, pointer hits and accessibility. Verify offscreen jumps and reverse selection.
7. Reuse GPU command storage and respect damage clipping. Keep the existing selection compositing contract.
8. Measure 100k and 1M lines, long paragraphs and repeated edits separately from renderer submission. Compare desktop CPU, each Vulkan adapter and browser CPU. Coordinate host checks with Ruvue without weakening tests.

## API and invariants

The Cargo metadata capability is `editor-window = 1`. Call `scene.set_editor_window(handle, true)?` after `text_area`. Only multiline fields support this opt-in. The default and `false` preserve complete layout. In window mode `editor_lines` covers the last materialized window including overscan. Offsets are UTF-8 bytes in committed text. Composition and password suppression still apply. AccessKit first and last runs carry the offscreen text but do not invent glyph boxes. Building an accessibility tree can still visit the full value.

* The editor shares committed strings with undo checkpoints using copy-on-write. Painting takes a shared reference. Normalized lines skip replacement allocations. Preedit materializes a temporary display of the requested hard-line window. The public owned display APIs still return a String. Inserting into contiguous text can move the suffix, and snapshots can force a copy.
* Index LF offsets relative to opposite ends of the string. Binary search both sorted halves, move the gap when editing and patch only replaced breaks. The first scan is linear. Distant edits can cross many lines. Reset and undo invalidate the index. Paragraph, field and label edits share grapheme validation. Custom authoring documents retain their own storage and history.
* Shape the caret window with overscan on both sides. Reuse the short-text shape cache by hard paragraph, preserve global byte ranges and rebase the baseline before device rounding. Hit testing searches adjacent visual rows, including ties. Reuse an editor command vector on the GPU. Stable collapsed caret moves via set_editor_selection damage a row band. Other operations can damage the whole field.
* For a single long, independently shapeable paragraph, index actual wrapped starts using measured chunks with lookahead. Use grapheme boundaries and restart after spaces or between supported non-ASCII clusters. Invalidate from a preceding break on edit and on changes to layout parameters. Contextual scripts, mixed direction, a long uninterrupted token, preedit and long paragraphs inside multi-paragraph input can still require full paragraph work. Fractional phases above previously unseen soft wraps need additional validation.
* Windows LCD sample accounting clips actual strike bounds and pixels before the existing admission limit. The former full-field path could exhaust the budget on invisible glyphs and switch rasterizers. Keep the old image difference as evidence.

## Reproduction

Use a Release build, keep the same font environment and set RUVIS_MATRIX_ROWS to 1000. Compare RUVIS_MATRIX_WINDOW=0 and 1 on the same binary. Use 1000000 with window mode for the scale probe. Without these variables the original 12-line workload remains active. The Skia CPU script takes an installed Chrome executable. Keep diagnostics outside timed frames.

Follow the [browser setup](web-settings.md) to activate Emscripten for the Skia CPU check. On Windows, run the native example without an argument for CPU or supply a decimal DXGI LUID for [Vulkan](skia-gpu.md).

```sh
cargo test --release -p ruvis --features skia-gpu,large-editor --test edit window_stress -- --ignored --nocapture --test-threads=1
cargo run --release -p ruvis --features skia-gpu,large-editor --example editor_matrix
cargo run --release -p ruvis --features skia-gpu,large-editor --example editor_matrix -- <adapter-luid>
python tools/editor_matrix.py <chrome-path>
```

## Measurements on Windows x64

> **Historical results.** The figures below refer to the original builds. Current checks use [desktop Skia CPU or Vulkan](skia-gpu.md) and [browser Skia CPU](web-settings.md).

Release eccec2f, 640 × 320, Chrome 159.0.8154.108. Moving a collapsed caret in the middle of the document. Values are P50 / P90 milliseconds per submission, excluding diagnostic readback and display latency. For 1,000 lines use the median of three rounds per configuration with alternating order, 10 warm-up and 100 measured frames. One million lines is a single scale check. Local regression jobs ran concurrently, so small timing differences are inconclusive.

| Backend | 1k full | 1k window | 1M window |
|---|---:|---:|---:|
| Windows CPU | 32.446 / 35.196 | 9.334 / 10.305 | 15.102 / 20.057 |
| ANGLE D3D11 Intel UHD | 23.429 / 26.737 | 0.246 / 0.250 | 0.293 / 0.310 |
| ANGLE D3D11 RTX 3060 Laptop | 25.744 / 29.972 | 0.337 / 0.529 | 0.392 / 0.521 |
| WebGL2 Intel UHD D3D11 | 35.0 / 56.7 | 0.4 / 0.6 | 0.4 / 0.6 |

The 12-line default workload comparing the previous release-mode build (19a015e) and the new one gave P50 values of 7.957 → 7.798 ms for CPU, 0.280 → 0.233 for Intel, 0.535 → 0.269 for NVIDIA and 0.6 → 0.5 for WebGL2. GPU image uploads were zero during the timed loop. Three caret positions and a selection were read back separately and matched the corresponding software reference. Selection and preedit still use layer composition.

The separate software edit test starts with a 440 × 260 scene and a 210 × 110 field. It times 1,000 grouped insertions plus rendering, with undo and redo verified afterwards. P50 / P90 in ms was 2.055 / 3.426 for 100k lines, 2.299 / 4.455 for 1M lines and 3.163 / 5.434 for a single 1,000,008-character paragraph with spaces. Initial construction through first render took 19.4, 38.3 and 457.9 ms respectively. The long paragraph requires an initial scan through measured breaks to reach EOF. This benchmark does not measure OS input latency or a screen reader.

## Host acceptance

With Ruvis eccec2f the isolated Ruvue rust-view and static-rust hosts explicitly enabled the API. The 27-step scenarios exercised selection, preedit cancellation, commit, undo, redo and navigation. At 1k and 10k lines all 12 end, start and return images matched complete layout. At 100k lines both hosts passed in window mode. A separate nine-frame scenario exercised same-row caret damage in all four configurations. These checks do not assert that the earlier 10k full-layout rasterizer matched the new one, or that the shipping Ruvue host opts in.

## Input feature checks

Windows x64 Release, `f338f5b` versus `fcc31ec`. Values are EXE bytes. The last two columns use identical application source with different features. Builds reused third-party dependencies under concurrent load.

| Application | Before | Ordinary fields | Large editor |
|---|---:|---:|---:|
| Ruvue textarea | 9,971,200 | 9,958,912 | 9,972,224 |
| RV-Explorer | 14,688,768 | 14,656,512 | 14,689,792 |
| Picker | 13,923,328 | 13,890,560 | 13,924,352 |

Ruvue uses `window`. Explorer and Picker also enable SVG, PNG, file clipboard and accessibility. The two candidate columns add `text-input` or `large-editor` without calling the viewport setter. A single Ruvue rebuild took 95.47 → 59.56 seconds. Lock contention invalidated the large build timing. Both Explorer binaries together took 111.03 → 107.98 / 105.23 seconds. With the full `desktop` preset they shrank by 512 / 0 bytes. These samples do not establish a compilation speedup.

Ruvue used isolated generated manifests. The CLI allowlist did not yet accept the new features. Both hosts matched all ten ordinary field reference images. Separate viewport tests covered 1,000 and 10,000 lines. Explorer tested filtering, backspace and nine picker actions at 125% scaling. Both generic hosts reference editor APIs even for templates without fields and cannot use `window` alone.

### Same-source window example

Windows x64 MSVC, rustc 1.100.1. Run `python tools/editor_features.py --reverse` and repeat without the flag. Before each pass update only the modification time of `crates/ruvis/src/lib.rs`, retaining the dependency cache. Each configuration builds the Release `frame` example twice and verifies window exit. Sizes are bytes and times are seconds. The last column lists both unchanged rebuilds. Background load and sample size preclude a speedup claim.

| Features | EXE | Reverse rebuild | Forward rebuild | Unchanged |
|---|---:|---:|---:|---:|
| `window` | 6,080,000 | 41.434 | 43.321 | 0.260 / 0.222 |
| `window,text-input` | 6,217,728 | 46.172 | 30.948 | 0.827 / 0.227 |
| `window,large-editor` | 6,232,064 | 40.362 | 25.943 | 0.397 / 0.259 |
