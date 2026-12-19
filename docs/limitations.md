# Unsupported and unverified capabilities

[Documentation](README.md) · [简体中文](limitations.zh-CN.md)

## Unsupported interfaces

| Area | Boundary | Available alternative |
| --- | --- | --- |
| Linux ANGLE windows | No native Wayland EGL surface | X11 with Vulkan, or software rendering |
| Native child surfaces | `surface-hwnd` requires Windows desktop | Composited bitmap frames |
| Shared hardware textures | Direct import requires D3D11 on the same adapter | CPU RGBA8 bitmap submission |
| Assistive text ranges | Wrapped AccessKit runs retain field bounds | [Scene grapheme boxes and line navigation](application.md) |

## Verification boundaries

A successful build proves compilation. A virtual Metal device, CPU Vulkan or software WebGL result applies to that device only. Verify physical GPU behavior on the deployment target. Native IME popup placement, late UI Automation subscriptions, display migration and driver reset also require system-level checks. The browser harness simulates composition and clipboard events. It cannot verify the system candidate window.

[Platform backends and runtime checks](platforms.md) · [WebAssembly and browser input](web-settings.md)

## Style and text boundaries

See [Native style and typography](style-typography.md). Standalone windows cycle focus. Embedding hosts opt into exit and transfer focus to the external target. Typography applies to a text node, excluding editors and independent per-span axes. The font must provide the requested feature or axis.

## Tracing stylesheet warnings

The six-library import check accepted 101 cases. The number of cases with warnings fell from 91 to 90. Warnings alone do not establish a rendering defect. For Tailwind and daisyUI, inspect the computed value and the native inputs before assigning a failure.

- Ruvue resolves nested selectors, conditional color support, inherited fonts and colors, and translation units. Check that the expected values reach the Scene.
- Ruvis accepts fractional affine transforms. Compare transformed bounds, glyph placement and hit tests at identical scales. Check text decoration and control borders separately from glyph strokes.
- Scene text exposes family, line height, alignment, wrapping and ellipsis through `TextStyle`. Pass node-wide OpenType settings through `Typography`. Test shaping with the same font file.
- Indicator painting is limited to supported semantic roles with an empty or panel visual. Button theming is separate. Check the role, appearance flag and input state before comparing paint.

For external stylesheets, validate diagnostic positions against the original file before tracing paint. A Pico example reported byte 83,368 in an 83,319-byte file. Ruvue must subtract the virtual source base when mapping a warning back to the external file. This is a compiler source mapping issue.

A standalone `<strong>Strong</strong>` under a window can produce RV9001 in the host. Ruvue owns semantic tag mapping and default weight inheritance. Ruvis accepts a numeric text weight. Preserve the original tag in the Pico regression. Track ordinary text backgrounds, host radius mapping, current-color outlines, animation timing and editor typography separately.

## CSS gallery differences under investigation

Reproduce with Ruvue’s `examples/css-gallery/gallery.py` and the original files below. These full-page cases are separate from the 40 focused visual checks. The values are mean absolute RGB channel differences over the 840 × 480 base frame at 1×, not acceptance limits.

| Fixture | MAE | Observed difference | Ruvue checks | Ruvis checks with identical inputs |
| --- | ---: | --- | --- | --- |
| Pico.rv | 13.525 | Secondary, outline, contrast and disabled buttons share the primary color | Compare matched rules, resolved colors and state bindings | Compare final fill, stroke, opacity and disabled theme painting |
| Bulma.rv | 8.546 | Buttons and tags have too little padding | Trace computed padding, units and box sizing | Measure content and border boxes and text insets |
| Tailwind.rv | 2.434 | Button positions and text widths differ | Compare layout constraints and resolved font settings | Isolate shaping, intrinsic advances and fractional positioning |

Ownership is open. Reduce each difference to a library-independent case before changing rendering. Preserve vendor styles, tags, samples and thresholds.

The eight-frame gallery reproduction measured the first Tailwind button at 115 × 36 in Chrome and approximately 123 × 36 natively. The generated code omitted the document root font stack. Bulma and Pure also exposed unresolved font sizes using em, percentages, var() and calc(). Verify root style propagation and unit resolution in Ruvue before testing system font fallback in Ruvis.
