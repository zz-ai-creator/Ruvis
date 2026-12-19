# Text layout and glyph rendering

[Documentation](README.md) · [简体中文](text.zh-CN.md)

Use `Visual::Text` for a label and `Scene::set_text_style` for paragraph settings. Parley shapes text, Fontique resolves faces and Swash rasterizes glyphs. Eligible Windows faces can use DirectWrite masks. Measure with the same family, weight, line height and width constraint used for drawing.

## Dictionary segmentation

Enable the optional `complex-scripts` feature on the application’s Ruvis dependency to embed ICU4X dictionaries through Parley. This enables dictionary word boundaries for Chinese and Japanese and dictionary-based line breaking where the script requires it. The feature enables `ui` and adds data to the executable. Cargo unifies it across dependencies on the same Ruvis package. It is off by default.

```toml
[features]
dictionary = ["ruvis/complex-scripts"]
```

The feature does not supply fonts or an input method. Ruvis text selection uses separate Unicode word boundaries. Enabling the dictionaries does not change double-click selection.

## Label flow and rasterization

- With `float-text` revision 1, set `Display::Block` on both the container and its in-flow `Visual::Text` child. Set `TextStyle.wrap` to true. Each line uses the interval between the intersecting left and right float margin boxes. If the full width is excluded, the next line starts below the nearest blocking float. Lines regain the full width once clear. Layout, software and GLES share logical breaks and origins.
- This handles preceding sibling floats in one block. The label remains one hit target. Nested inline spans, inherited floats across formatting contexts and editable text flow are outside this contract. After rendering, `text_metrics(h, None)` reports the resulting first baseline, widest advance and block height. An explicit different width measures a standalone paragraph.
- On Windows, `directwrite-masks` revision 1 uses the file and face index from the shaped glyph. The CPU retains foreground coverage and GLES caches masks in an atlas. Both composite onto the current destination. Opaque, untransformed horizontal labels use RGB stripe masks through 48 physical pixels and grayscale above that size. Unsupported faces, color fonts, transformed text, translucent ink and unavailable native masks retain the portable path. Editors use their own rendering path.

A paragraph shares font families, alignment, wrapping and line height. Each run sets text, size, weight, ink, italic and underline. Runs share shaping and line breaking, including float exclusions. They share a hit target and a focus stop. Use separate nodes for independently actionable regions. Font availability affects italic faces. Windows RGB text uses fractional glyph placement. On the Windows LCD path the underline leaves a gap around descenders. Ink bounds can extend beyond the line box.

## Inline measurements

- `fractional-advances` revision 1 keeps intrinsic text widths fractional through layout. Intrinsic boxes round advances up to the next 1/64 logical pixel. Glyph positions and `text_metrics` retain the original advances. After rendering, `scene.layout_bounds(h)?` returns the visible node’s absolute logical border box as `[x, y, width, height]`, including scrolling and popup placement before transforms. Fully clipped nodes return `None`. Use `bounds` for snapped physical drawing bounds. Adjacent labels share a snapped edge after their advances accumulate.

[Text editing and IME](editor.md) · [Layout, sizing and overflow](layout.md)
