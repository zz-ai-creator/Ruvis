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

**Transformed text.** In the upper crop [0,400) × [0,39) of the 400 × 200 floating label fixture (`tools/css-compat/floating.py` in Ruvue), both hosts match each other in all five states. Chrome ink starts at x=54 and native ink at x=55, both ending before x=77. Focus, filled and clear each differ at 95 pixels, with peak channel errors 199, 228 and 199. This crop cuts through the glyphs. Check the full text separately. Isolate `Title` at 14 px with unit line height, 40 px container padding, `translate: -12.5% calc(-50% - .125em)` and `scale: .75`. Compare the untransformed origin, resolved font, transform origin and filtered layer independently. The evidence does not establish a uniform offset or a rasterizer cause.

**Form validity.** `Scene::set_required` and `Scene::set_invalid` expose host state to accessibility. HTML constraint validation belongs to the host. Test an optional valid field with `aria-invalid=true` separately from an empty required field without that attribute. Do not derive `:invalid` from the accessibility flag.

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

**Windows generic font metrics.** On Simplified Chinese Windows, “Save changes” at 14px and weight 600 with `ui-sans-serif, system-ui, sans-serif` selects Microsoft YaHei UI Bold in both Ruvis and Chrome 159. The raw Ruvis advance is 94.54785px and Chrome's text range is 94.5625px. Verify layout bounds separately from raw advances. Check explicit family priority and the installed UI and document families on each platform.

The `system-ui` 400 and 600, explicit Arial before `system-ui` at 600, and `ui-sans-serif` before `system-ui` at 600 probes match Chrome exactly. With the body cascade applied, gallery default/focus MAE is 0.631/0.623 for Daisy, 0.150/0.394 for Tailwind and 0.149/0.150 for Bulma. Local checks remain open for the Pure button group (5.380) and Pico Actions on first Tab (2.123).

### Inline button groups

All 12 gallery frames meet the full-frame MAE threshold. The Pure button group still overflows vertically where Chrome lays out adjacent buttons horizontally. Reproduce with sibling inline-block boxes separated by whitespace inside a block. Assert individual bounds, wrapping, spacing and right-edge paint independently of the frame score.

Check CSS mapping of `display: inline-block` (Pure.css byte 4012), `word-spacing` and `border-right` in Ruvue. Verify atomic inline layout, baseline alignment and spacing in Ruvis. Independent border colors already exist via `Scene::set_border_colors`. Check the resolved right width and color before diagnosing painting. Ruvue owns html and body inheritance, root-relative units, independent box layout and background propagation. Ruvis handles generic layout and painting.

### Document root inheritance

With a 16px initial font size, set html to 125%, body to 75% and a child to 6rem × 2em. The root computes to 20px and the body to 15px. Chrome reports 120 × 30px, while the affected Ruvue build reports 72 × 24px. Reverse the parent and child rule order and check that an inherited color cannot override a directly specified child color. Verify computed styles in Ruvue separately from independent root and body geometry and background propagation.

Ruvue computes inheritance, font sizes and variables separately for html (`:root`), body and window, with rem anchored to html. The six root cascade frames match Chrome with zero MAE. Ruvue reports 50/50 visual checks, 12/12 gallery frames, 101/101 compatibility cases and 11/11 style checks passing. Check background propagation separately from box geometry. The local Pure and Pico differences remain open.

**Selector regression (resolved in Ruvue).** For `html > body > window > div`, a failed shorter prefix must leave longer valid paths eligible. A Ruvue unit test covers this case before layout and painting.

**Root margin collapse (CSS-20, resolved in Ruvue)**

Ruvue isolates the root formatting context and uses block flow for the document window. This resolves the 10px margin discrepancy and a 12px first-child discrepancy. All 11 added frames match Chrome exactly.

```css
html { width: 80%; margin: 10px auto; }
html body { margin: 20px auto; padding: 4px; width: 50%; }
window { display: block; }
.target { width: 100%; height: 64px; }
```

**Scroll propagation and boundary feedback (CSS-21, open)**

Ruvis 0.2.1 applies one `ScrollChain` policy per viewport. Test `overscroll-behavior: auto contain` with a diagonal wheel event at both limits of a nested viewport. Horizontal movement should reach the parent while vertical movement remains contained. The API cannot choose policies per axis or distinguish local boundary feedback for `contain` and `none`.

**System cursors and editor selection (CSS-22, open)**

`Cursor` lacks native `wait`, `help` and `progress` variants. `set_selectable` enables selection on ordinary text and rejects enabling it on an editor. Verify editor selection policy separately against browser behavior for editable and read-only fields, including drag selection, keyboard extension and copy.

Ruvue reports passing generated-host checks for dynamic changes to a shared scroll policy, ordinary text selection, supported cursors and progress bar appearance. These checks do not cover the open cases above.

**Inline text spans (CSS-23, open)**

`TextRun` carries size, weight, foreground, italic and underline. A highlighted span needs its own background across wrapped lines. Inline code and keyboard samples need independent font families within the same paragraph. Verify line breaks, fallback glyphs, selection and paint bounds together.

The host can already map lists, headings, groups, descriptions, mixed checkbox states, visibility and autofocus. It must defer focus under hidden ancestors. Numbering, legend association and layout, disabled fieldset propagation, title hints and scroll event mapping remain host integration questions.

**Translation after pointer release (CSS-24, resolved in Ruvue)**

Four release and theme frames retained a one-pixel vertical shift despite passing the aggregate checks. A standalone test with registry Ruvis 0.2.1 translated a 160 × 40 panel down one logical pixel. Without a reset the translation persisted. Applying `set_transform(h, Affine::default())` restored the complete frame and hit target immediately and at 1 and 3 seconds. Hosts should compare previous and current transforms after resolving independent translation on both sides. Ruvue corrected the previous transform comparison on the 0.2.1 compatibility path. Mean absolute error returned to baseline in all four frames.

**Inset shadow geometry (CSS-25, open)**

`Scene::set_inset_shadows` accepts nonnegative spread and ink only. Neither axis offset nor blur is expressible. Compare `box-shadow: inset 0 0 6px rgba(0,0,0,.2)` with a separate asymmetric offset case on rounded and square boxes. Verify the padding edge, layer order and clearing on software and GLES.

**Pointer targeting (CSS-26, open)**

There is no independent pointer exclusion flag. `set_pointer_click` opts a group into click routing. An inert overlay can be skipped by `hit_test` yet still be returned by `hovered_node`. Verify two overlapping focusable buttons with `pointer-events: none` on the upper button. Hover, press, release and context should reach the lower button while Tab still reaches the upper button. Test an explicitly re-enabled descendant and dynamic removal of the rule. This behavior still needs an end-to-end comparison.

Include generated decorations in the same test. Place an absolutely positioned decorative box above a sibling button. With pointer exclusion enabled, verify that `hit_test`, `hovered_node` and `pressed_node` all identify the button and that it activates exactly once. The decoration must remain visible without a separate accessibility node. An unregistered panel already creates no AccessKit node, but a text leaf may supply a fallback label. Use `set_accessibility_hidden` only for a purely decorative subtree. Pointer exclusion alone must not hide meaningful content from assistive technology. The host classifies generated content and resolves inherited pointer policy. Scene routing must apply that policy independently of accessibility.

**Text paint and tab stops (CSS-27, open)**

Scene text has no public settings for `text-shadow`, `text-underline-offset` or `tab-size`. Font-derived underline placement does not expose an author offset. Compare each property separately using a blurred glyph shadow, underlined descenders and preserved tabs at two different starting advances. Check wrap positions, ink bounds and clearing. Ruvue owns whitespace processing and computed values. Ruvis owns shaping, positioning and painting.
For preserved `A	B`, compare `tab-size: 2` and `8` with the same font. Compare `A B` and `AB` with and without `word-spacing`. Only the separator advance should change. Cross-check the inline button group case above. `Typography::letter_spacing` cannot express word spacing. In a 60 px box, compare a long unspaced English word under `overflow-wrap: normal` and `break-word`. Check actual lines and min-content width separately. `TextStyle::wrap` controls width-constrained line breaking without a separate emergency break policy.

**Forced colors (CSS-28, open)**

The desktop theme signal does not identify forced colors. No public API exposes activation, the system color palette or changes to either. Verify inactive and active startup, switching modes while a window is open and changing the palette while active. Compare system canvas, text, button and selection colors against platform values. Ruvis should expose platform state and updates. Ruvue evaluates media queries and resolves system colors. Keep diagnostics when the platform state is unavailable.

**Single-line editor baseline and placeholder coverage (CSS-29, open)**

At 1× in a 320 × 160 viewport, use a 260 × 68 border-box input with 8 px padding, no native appearance, border or outline, a white background and Arial 36 px at weight 700. Compare placeholder and typed `MMMM` in the physical crop [20,120) × [8,60). In the 0.2.2 captures, opaque ink spans [20,46) vertically in Chrome and [21,47) in both hosts. Comparing relative to the ink top yields identical opaque pixels. Keep absolute coordinates for acceptance. Vary odd and even heights and normal versus explicit line height to isolate line-box placement from font metric rounding. Fixed height does not use the stretched editor baseline branch.

In a separate aligned 50% blue placeholder case, both hosts match each other but differ from Chrome at 772 pixels with peak channel error 21. Solid interiors match. Opaque text matches exactly. Both translucent renders have equal red and green channels throughout the crop. Compare grayscale glyph coverage, preblending and layer opacity independently before attributing the discrepancy to a rasterizer. Retain the original comparisons in `tools/css-compat/placeholder.py` in Ruvue.

**Pointer precision and hover capability (CSS-30, open)**

`PointerDevice` identifies an event source, `Scene::contact` describes an active contact and `last_input_modality` records recent interaction. Neither these APIs nor `WindowState` provide a stable primary pointer capability snapshot or change notifications. A keyboard event or touch on a hybrid device cannot determine mouse availability.

As with CSS-28, expose platform observations independently from media query evaluation. Distinguish unknown state from confirmed absence. Track primary precision and hover separately from the set of available devices for `pointer`, `hover`, `any-pointer` and `any-hover`. Verify startup before input, mixed touch and mouse use, keyboard navigation and device attachment or removal. Compare with browser queries on matching hardware and retain diagnostics where observations are unavailable.

## Desktop diagnostics and input boundaries

**Available.** After a successful frame, join `Scene::snapshot()` and `display_list()` to host IDs. Record physical `Draw.bounds` and `Draw.clip`, logical `layout_bounds`, `scroll_range` and `horizontal_range` separately. The snapshot contains visible primitives and semantic fields. It omits unmounted or fully culled content and can include sensitive editor values. Redact values before exporting. Compare the platform accessibility tree separately. On Windows an owned window can appear under its owner's UI Automation descendants. Filter matches by the nearest native window handle before invoking an action.

**Verified limits.** A clipped rectangle alone cannot establish accidental overflow. A scroll viewport, transformed content and an unexpectedly cropped control can have similar geometry. Compare against declared host visibility and overflow policy. Use `local_point` for pixel hit checks. For capture, establish thread DPI awareness before measuring the physical client rectangle. Record the capture method and scale. At 125% a capture-coordinate mismatch and a flex child exceeding its container are separate failure modes. Recheck a minimal layout with both client capture and scene output before assigning renderer responsibility.

**Input.** Windows desktop reads the system double-click interval and rectangle. Other hosts default to 450 ms and four physical pixels per axis. Both presses must target the same control. See [input capabilities](integration.md). The host maps event declarations and handles selection policy. Check focus, modifiers, text selection, drag cancellation and nested scrolling separately. A rejected template binding does not establish a native routing failure.

**Proposed checks.** Correlate bounded `Scene::trace` events, host state and binding updates, `set_render_timing(true)` statistics and presentation callbacks by window and frame. Count repeated presents separately. A click-to-visible-content measurement includes work outside the renderer. The host should serialize this data and flag missing expected IDs. Repeat at 1×, 1.25× and 2× with ordinary and maximized windows, then across monitors and platforms. Record backend, fonts and capture provenance. Offscreen success alone does not validate window presentation.

## File transfers and platform services

A scene can route a file list between sibling drop regions through `listen_drag_source` and `listen_drop`. A host must relay offers between independent scenes. Delivery transfers paths only. The application validates the destination and performs any filesystem changes.

Use `desktop::SystemClipboard` with `ui::Clipboard` and `Transfer::Files` for native file lists where supported. Read with `application/x-file-list`. Preserve platform errors and keep the clipboard alive on Linux. This interface has no native cut or move intent. Recycle bin operations, default application launch and shell icon lookup require separate platform services. Never substitute permanent deletion for an unavailable recycle operation.
