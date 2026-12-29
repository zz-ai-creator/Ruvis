# Text layout and glyph rendering

[Documentation](README.md) · [简体中文](text.zh-CN.md)

Use `Visual::Text` for a label and `Scene::set_text_style` for paragraph settings. Skia selects faces with `FontMgr` and `Typeface`. Skia Paragraph shapes and lays out text. Measure with the same family, weight, line height and width constraint used for drawing. On Windows, Skia can use the system DirectWrite API internally.

## Line breaking and fonts

`ui-core` enables `skia-safe/textlayout`. Windows uses external ICU data from the pinned Skia SDK. Ship the matching `icudtl.dat` next to your executable. Programs in one directory must share the same data. Other targets use their platform SDK. Line breaks depend on the text language, Skia’s Unicode data and available fonts. Browser hosts need to register font data.

`complex-scripts` remains an alias for `ui`. Ruvis uses separate Unicode word boundaries for double-click selection.

## Label flow and rasterization

- With `float-text` revision 1, set `Display::Block` on both the container and its in-flow `Visual::Text` child. Set `TextStyle.wrap` to true. Each line uses the interval between the intersecting left and right float margin boxes. If the full width is excluded, the next line starts below the nearest blocking float. Lines regain the full width once clear. Layout, software and Skia Vulkan share logical breaks and origins.
- This handles preceding sibling floats in one block. The label remains one hit target. Nested inline spans, inherited floats across formatting contexts and editable text flow are outside this contract. After rendering, `text_metrics(h, None)` reports the resulting first baseline, widest advance and block height. An explicit different width measures a standalone paragraph.
- Skia draws labels, editors and canvas text. LCD eligibility depends on the surface pixel geometry, opacity and transform. Intermediate transparent layers cannot assume an RGB stripe order.

A paragraph shares font families, alignment, wrapping and line height. Each run sets text, size, weight, ink, italic and underline. Runs share shaping and line breaking, including float exclusions. They share a hit target and a focus stop. Use separate nodes for independently actionable regions. Font availability affects italic faces. Ink bounds can extend beyond the line box.

## Inline measurements

- `fractional-advances` revision 1 keeps intrinsic text widths fractional through layout. Intrinsic boxes round advances up to the next 1/64 logical pixel. Glyph positions and `text_metrics` retain the original advances. After rendering, `scene.layout_bounds(h)?` returns the visible node’s absolute logical border box as `[x, y, width, height]`, including scrolling and popup placement before transforms. Fully clipped nodes return `None`. Use `bounds` for snapped physical drawing bounds. Adjacent labels share a snapped edge after their advances accumulate.

[Text editing and IME](editor.md) · [Layout, sizing and overflow](layout.md)

## Windows builds

Set `RUVIS_ICU_PROFILE` to `zh-en` (default, Simplified Chinese, Traditional Chinese and English), `multilingual` (all five dictionaries), `minimal` (rules without dictionaries), `cjk` (same shared CJK dictionary as `zh-en`) or `full` (unaltered SDK data). Alternatively set only `RUVIS_ICU_LANGUAGES`, for example `en,zh-Hans,ja,th`. All trimmed profiles keep the same rule programs. Omitting dictionaries may change wrapping. This selection does not install fonts, localize the application or restrict input.

Build separate profiles in separate target directories. Run `python tools/icu_build.py --manifest-path crates/ruvis/Cargo.toml --features desktop --example grid --dest target/grid-app` to stage a self-contained directory. The tool reads optional `[package.metadata.ruvis.icu]` settings from the selected package. Keep the data and binary together when moving, installing or updating. Disable upstream Skia default features and avoid calling the SDK data extractor in a shipping executable. Inspect the resulting feature graph and check the actual files.

The public `ui::prepare_text_data()` reports missing, unreadable or mismatched data. Scene construction, Canvas2D creation and document layout check automatically. The result is cached until process exit. Use the matched file and restart after correcting an error. [Configuration and deployment details in Chinese](icu.zh-CN.md).
