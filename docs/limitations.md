# Unsupported and unverified capabilities

[Documentation](README.md) · [简体中文](limitations.zh-CN.md)

## Current support and historical probes

Earlier measurements are reproduction data, not current failure counts. IDs belong to Ruvis. See the [integration contract](integration.md) and [correctness plan](correctness.md).

- Native APIs cover hit testing, focus and activation, targeted blur, offscreen boxes, [size containment](inline.md) and [persistent top layers](effects.md).
- Tab stops, underline offsets and text shadows cover ordinary text. Windows supplies system colors, pointer capabilities and file picking. Sliders expose semantics and requests. The host owns stepping, gestures and appearance.
- Ruvue owns CSS parsing, form validation, tag defaults and diagnostics. Recheck the renderer with matching inputs before attributing historical differences.

## Pre-P8 audit

Static review covered Ruvis `2231965` and local Ruvue main `a4bf19a`. Ruvue pins 0.2.3 in `ruvue-build/src/renderer.rs`. Its `ruvue-backend-ruvis/src/emit/runtime.inc` still calls `set_layer_style`, `set_inset_shadows` and the unified `set_scroll_chain`. The development host uses `LayerFill` and `Effect::Blur`. Verify native support and host mapping separately. Historical Chrome measurements remain reproduction evidence. This audit did not recapture them.

The table records the P7 baseline and initial plan. See [advanced effects](gpu-effects.md) for the current implementation, direct GPU paths and fallback boundaries.

| Proposed order | Work and acceptance |
| --- | --- |
| P8-8 establish controls | Pin browser, fonts, adapter, backend and scale. Save per-frame RGBA, difference bounds, `gpu_effect_passes`, `gpu_effect_fallback_pixels`, `gpu_fallback`, `gpu_upload_bytes` and `gpu_readback_bytes`. Classify direct, hybrid, software fallback and errors separately. |
| P8-4 masks | Ordinary and precise layers each have a single mask. Add ordered union, intersection, subtraction and exclusion. Test nested clips and dynamic removal. |
| P8-7 compositing | Isolate combinations of transforms, rounded clips, radial masks and blends beyond `SourceOver`. Prioritize direct GPU support by fallback area and upload volume. |
| P8-5 outlines | Extend dotted and dashed software outlines to direct GPU rendering. Compare corners, offsets and partial repaints. |
| P8-6 text | Transparent editor LCD is verified only in software. Check grayscale fallback, text shadows and selection separately and record platform differences. |
| P8-1 through P8-3 reuse existing APIs | Verify precise gradients with coincident stops, inset and outer shadows with offset and spread, then Gaussian blur and filter order. Compare isolated native cases before generated hosts. |
| P8-8 full regression | Replay strict fixtures and independent probes on software, integrated and discrete GPUs and WebGL2. Verify execution paths even when pixels match. |

Track [device startup](device-lifetime.md) separately. P7 Intel and NVIDIA cold first frames took 182.39 and 182.53 ms, within the 200 ms gate. Disk-cache initialization took 33.28 and 262.42 ms, both above the 30 ms gate. Keep the original gates and include preparation costs.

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

See [Native style and typography](style-typography.md). Standalone windows cycle focus. Embedding hosts opt into exit and transfer focus to the external target. Labels and editors share node-level typography. Independent per-span axes remain unsupported. The font must provide the requested feature or axis.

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

Ruvue reports that an unmapped `display: inline-grid` inside a block switches content but fails to overlap items in the same grid cell. The four frames differ from Chrome by 1024, 1024, 896 and 1024 pixels. Changing only the parent to flex yields exact matches on both native paths. Run `tools/css-compat/siblings.py <cli> --browser <chrome> --strict` with and without `--flex`. Verify the emitted grid placement first. In a separate text line, check the atomic box width, wrapping and baseline alongside text independently of internal cell overlap.

Run `tools/css-compat/tabs.py` in Ruvue with and without `--mixed`. With an explicit `span` following the checkbox inside a label, both native hosts match Chrome in all three frames. With a direct text node instead, both paths stop at Ruvue diagnostic `RV9001` before native layout. Keep the original markup for each test. Once the host can emit mixed content, verify baseline alignment, wrapping, label activation and independent checkbox focus.

**Parent font metrics in atomic lines (CSS-42, native API available)**

Use `font_strut` for the parent baseline. Widths 36 and 60 fit within 96. Changing 36 to 48 forces a break. Hosts must supply inherited fonts and line height. [Inline layout and advanced typography](inline.md)

**Dynamic `display: contents` (CSS-44, native API available)**

`set_display_contents` temporarily flattens wrappers while retaining logical ancestry. Test nested toggles, focus, selection and sibling position. [Inline layout and advanced typography](inline.md)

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

**Scroll propagation and boundary feedback (CSS-21, native support)**

Use `set_scroll_chain_axes` for X and Y. `set_scroll_feedback` enables independent boundary accumulation. `take_scroll_boundary` drains signed logical pixels. Hosts supply visual feedback. Test diagonal motion in nested viewports.

**System cursors and editor selection (CSS-22, open)**

`Cursor` lacks native `wait`, `help` and `progress` variants. `set_selectable` enables selection on ordinary text and rejects enabling it on an editor. Verify editor selection policy separately against browser behavior for editable and read-only fields, including drag selection, keyboard extension and copy.

Ruvue reports passing generated-host checks for dynamic changes to a shared scroll policy, ordinary text selection, supported cursors and progress bar appearance. These checks do not cover the open cases above.

**Inline text spans (CSS-23, native API available)**

`set_run_styles` adds family, background, overline and strike per TextRun. Check font availability and template mapping separately. [Inline layout and advanced typography](inline.md)


The host can already map lists, headings, groups, descriptions, mixed checkbox states, visibility and autofocus. It must defer focus under hidden ancestors. Numbering, legend association and layout, disabled fieldset propagation, title hints and scroll event mapping remain host integration questions.

**Translation after pointer release (CSS-24, resolved in Ruvue)**

Four release and theme frames retained a one-pixel vertical shift despite passing the aggregate checks. A standalone test with registry Ruvis 0.2.1 translated a 160 × 40 panel down one logical pixel. Without a reset the translation persisted. Applying `set_transform(h, Affine::default())` restored the complete frame and hit target immediately and at 1 and 3 seconds. Hosts should compare previous and current transforms after resolving independent translation on both sides. Ruvue corrected the previous transform comparison on the 0.2.1 compatibility path. Mean absolute error returned to baseline in all four frames.

**Inset shadow geometry (CSS-25, native API available, integration pending)**

Use `set_inset_shadow_layers` for offsets, blur and signed spread. See `shadows` and `rounded_inset_priority_and_clear` in `tests/effects2.rs`.

`Scene::set_inset_shadows` accepts nonnegative spread and ink only. Neither axis offset nor blur is expressible. Compare `box-shadow: inset 0 0 6px rgba(0,0,0,.2)` with a separate asymmetric offset case on rounded and square boxes. Verify the padding edge, layer order and clearing on software and GLES.

Ruvue reports matching geometry for two 320×40 inputs in `tools/css-compat/input_direction.py --strict`. Of 1,348 differing pixels, 624 along the top edges and 624 along the bottom edges correspond to missing inset shadows. The remaining 100 are unclassified. Reproduce with `box-shadow: 0 1px rgba(0,0,0,.02) inset, 0 -1px rgba(255,255,255,.1) inset`. Test each layer separately and together before repeating the original comparison.

**Pointer targeting (CSS-26, available)**

There is no independent pointer exclusion flag. `set_pointer_click` opts a group into click routing. An inert overlay can be skipped by `hit_test` yet still be returned by `hovered_node`. Verify two overlapping focusable buttons with `pointer-events: none` on the upper button. Hover, press, release and context should reach the lower button while Tab still reaches the upper button. Test an explicitly re-enabled descendant and dynamic removal of the rule. This behavior still needs an end-to-end comparison.

Include generated decorations in the same test. Place an absolutely positioned decorative box above a sibling button. With pointer exclusion enabled, verify that `hit_test`, `hovered_node` and `pressed_node` all identify the button and that it activates exactly once. The decoration must remain visible without a separate accessibility node. An unregistered panel already creates no AccessKit node, but a text leaf may supply a fallback label. Use `set_accessibility_hidden` only for a purely decorative subtree. Pointer exclusion alone must not hide meaningful content from assistive technology. The host classifies generated content and resolves inherited pointer policy. Scene routing must apply that policy independently of accessibility.

**Text paint and tab stops (CSS-27, native API available)**

Labels accept tab stops, underline offsets and shadows. Use `ParagraphStyle` for word spacing and break policies. Hosts own whitespace collapse and inheritance. [Inline layout and advanced typography](inline.md)

**Forced colors (CSS-28, partial)**

On Windows, `Scene::system_environment()` exposes optional `forced_colors` and `palette` fields. Subscribe with `on_system_environment`. The 528 diagnostics in the 0.2.3 six-library audit count historical occurrences.

Test both startup states, live changes and palette-only changes. Hosts evaluate media queries and system colors. Keep unknown values on other platforms without injected data. Theme alone cannot establish forced colors.

Include `ButtonText` in palette checks with forced colors both on and off. Resolve it from the platform independently of the outline style (CSS-50).

**Dotted box outlines (CSS-50, native API available, integration pending)**

Use `set_outline_pattern` for dots or dashes and `SystemPalette::button_text` for color. See `outline_patterns`. Untransformed outlines support direct rendering with GPU effects enabled. Check joins and seams independently.

Ruvue verified ordinary text and panel solid outlines with `set_outer_outline` and `set_outline_offset` on 0.2.3. Outline regions matched Chrome RGB across four paths and three frames each. Four six-library diagnostics remain for `outline: 1px dotted ButtonText`. The old box API accepted width and ink only. Canvas and vector dashes do not expose a box outline style.

Isolate the two gaps with a dotted outline in a literal color and a solid outline in `ButtonText`. Then retest the original declaration. Check corner spacing, offsets, ancestor clipping and damage after removal at multiple scales. Keep diagnostics for unsupported styles and unavailable system colors.

**Single-line editor baseline and placeholder coverage (CSS-29, native support)**

Windows layout-aware fields center a normal line before splitting extra leading. Translucent hints average DirectWrite stripes before luminance transfer and opacity. `placeholder.py` matched Chrome in 20 field crops across two hosts and five states for Arial and Tailwind. Other rasterizers require separate checks.

**Pointer precision and hover capability (CSS-30, partial)**

Windows exposes primary precision, hover and aggregate capabilities through `SystemEnvironment::pointers`. The primary device can be unknown. Use the CSS-28 subscription. The 52 diagnostics refer to 0.2.3.

`PointerDevice` identifies an event source, `Scene::contact` describes an active contact and `last_input_modality` records recent interaction. Neither these APIs nor `WindowState` provide a stable primary pointer capability snapshot or change notifications. A keyboard event or touch on a hybrid device cannot determine mouse availability.

As with CSS-28, expose platform observations independently from media query evaluation. Distinguish unknown state from confirmed absence. Track primary precision and hover separately from the set of available devices for `pointer`, `hover`, `any-pointer` and `any-hover`. Verify startup before input, mixed touch and mouse use, keyboard navigation and device attachment or removal. Compare with browser queries on matching hardware and retain diagnostics where observations are unavailable.

**Inherited visibility (CSS-31, native support)**

`set_visibility` keeps layout, resolves the nearest explicit value and permits visible descendants through hidden ancestors. Ancestor clipping and accessibility exclusion remain independent. Check host mapping with `validator.py --hint`.

**Keyboard focus on zero-area controls (CSS-32, native support)**

Keyboard order includes mounted zero-area controls without adding pointer area. Display suppression, disabling and modal scope still apply. Host assertions must not require a painted rectangle. Recheck `relations.py --modal-focus`.

**Square corners on outer shadow spread (CSS-33, native support)**

Expand the shadow silhouette before evaluating coverage. Square corners stay square. `shadows.py --spread` matched Chrome across six captures. Verify blur and offsets separately.

**Button appearance inside a list (CSS-34, unassigned)**

After the host corrected default clipping on semantic containers, the menu shadow matches Chrome. In a 320×200 viewport, the two native outputs agree across initial, hover, press and release. Each frame differs from Chrome by 902 pixels confined to the 120×40 button at [8, 8, 128, 48). Compare a plain button inside a list with and without its label, then isolate default appearance, computed border and font metrics before assigning the difference.

**Focusable containers without activation (CSS-35, available)**

Place a nonempty `div tabindex="0"` before a button. Chrome focuses the container on the first Tab and the button on the second. The host rejects the binding. In Ruvis, `Role::Group` fails the interactive role check for sequential and programmatic focus. `set_tab_stop` only changes navigation exclusions and `set_pointer_click` only opts into pointer routing.

Track Ruvue CSS-32 here. Ruvis CSS-32 covers zero-area controls separately. Consider explicit group focus eligibility independent of role interactivity and pointer routing. Use `set_tab_stop` to include the group for `tabindex="0"` and skip it for `tabindex="-1"`. Both allow programmatic focus within the active modal scope. Neither should prevent navigation to eligible descendants. Verify forward and backward Tab, programmatic focus with and without a Tab stop, and `:focus-within` when focus moves to a child or leaves the group. Preserve group semantics without adding a click action or implicit Enter or Space activation. Check that ordinary groups remain skipped.

**Independent progress track and fill (CSS-36, partial, Ruvue CSS-33)**

Ruvue's `codex/css-paint` combines Ruvis 0.2.3 range semantics from `Scene::set_progress` with ordinary layout boxes for a horizontal determinate `appearance:none` track and fill. With unmodified daisyUI `progress.css`, the 160×8 test now yields 0, 640 and 1280 fill pixels at 0%, 50% and 100%. Both hosts match Chrome across the entire RGB frame. Restoring native appearance was checked only for removal of custom painting.

Run `tools/css-compat/progress.py --strict` in Ruvue. During event integration verify that hits on `$progress-value` and `$progress-track` resolve through their ancestors to the original progress element. Indeterminate motion and forced colors remain open. Verify rounded clipping and GPU rendering separately.

**Asymmetric border corners (CSS-37, native support)**

Uniform-width mixed circular corners use a tessellated centerline. GPU composition caches eligible corner masks. Per-side colors, unequal widths and transformed boxes retain their existing paths. Run `text_corners.py --strict` and the bound variant.

**Solid backgrounds on ordinary text (CSS-38, native support)**

`set_text_background` sets or clears a solid text box fill without changing metrics. Host mapping is separate. The original unclipped `text_bound.py` template can still fail validation with RV9001 before painting.

**Software layer backgrounds exceed their box (CSS-43, native support)**

Software layer backgrounds sample the local box, independent of overflowing glyph and child bounds. Native regression checks 1×, 1.25× and 2× with mutation and removal. Host coverage depends on CSS-38.

**Conic backgrounds and radial masks (CSS-39, native API available, integration pending)**

Use `set_precise_layers` for physical aspect ratio, repeats and coincident stops. See `physical_angle_and_mask` and `repeat_stops_and_restore`. The following gradient restrictions apply to legacy `LayerFill`.

Software Scene layers support `Field::Conic` backgrounds and a `Field::Radial` alpha mask via `Scene::set_layer_style`. Version 0.2.3 rejected this style on GPU. Opaque targets now support hybrid compositing. Coordinates are normalized independently by axis. Angles start on positive X and increase clockwise in turns. Stops require 2–256 strictly increasing positions in [0, 1]. A single revolution does not implement arbitrary repeating periods or coincident hard stops. Canvas2D and retained Drawing brushes accept `Gradient::conic` in radians. Scene also supports a circular two-stop subtree mask via `set_radial_mask` on software and GLES.

A ray from center to bottom right in a 160 × 80 box measures 26.565°. The legacy UV path gives 45°. Compare square and rectangular boxes with identical stops and record the host API.

Ruvue resolves custom property registration and cascade. Test dynamic start angles, rectangular boxes, repeated sectors, hard seams and a masked progress ring at 0%, 50% and 100%. Compare software and direct GPU support separately. Keep diagnostics for unsupported combinations.

**Software blur and backdrop blur (CSS-40, native API available, integration pending)**

See [Layer effects](effects.md) for the native API and verification scope. The following notes describe the earlier baseline and remaining integration checks.

Ruvue's `tools/css-compat/blur.py` at `167eeed` compares a 96 × 96 white box with a black left half and a 4 px blur. Both software hosts using Ruvis 0.2.3 report gray values 117 and 138 at x = 47 and 48 on the center row. Chrome reports 115 and 140. Blur differs at 3,422 pixels (MAE 5.5085), backdrop blur at 1,932 (MAE 1.2146). Removing the effect restores exact agreement. Check the three box passes and layer clipping independently before assigning a cause. The original GPU comparison was not run. The new GaussianBlur and backdrop probe matches all three Chrome regions. Legacy Blur keeps its box semantics.

**Persistent top-layer elements (CSS-41, native API available, integration pending)**

Use `set_top_layer(h, true)` to promote, false to restore, and `top_layers()` to inspect ordering. See `persistent`.

The separate `anchored_overlay_with` API creates a transient root and `dismiss` removes its subtree. For persistent layers the host manages outside presses, Escape, `beforetoggle` and `toggle`.

Verify that cancelling opening leaves stacking and focus unchanged. Open two manual popovers, edit a child and click outside, then press Escape. Both must stay open. Close either independently, reopen it and check handles, text, selection, listeners, focus, hit order and accessibility. Also verify automatic dismissal separately.

Ruvue reports that after Escape closes an autofocus auto child, Chrome leaves focus on the document body for an auto parent and restores the child trigger for a manual parent. Verify both with original listeners attached. In candidate `2a691cd`, hiding the focused control can redirect focus to the first sequential control. Calling `set_focusable(h, Some(false))` before hiding clears that control's focus but also changes its eligibility. `Input::Blur` affects window interactions including captures and hints.

Use `blur_if_focused(h)` to clear matching focus. Verify IME cancellation, pending Space activation, a single notification, repeated calls and modal confinement.

**Resolution queries before layout (CSS-45, available)**

Ruvue reports exact RGB matches at 1×, 1.25×, 1.5× and 2× on both hosts using Ruvis 0.2.3. Reconstructing scale from dimensions can lose adjacent values through rounding. The local `raw-input=1` candidate exposes `Scene::scale_factor()` independently of layout and snapshot availability. Verify adjacent representable scales before and after resize, including pending damage. Precision remains limited to `f32`.

Ruvue verified the candidate against Chrome in two hosts, six frames each, with zero RGB differences. At 240 × 240, scales 1.886436104774475 and 1.8864362239837646 both produced a physical width of 453 and a logical width of 240.13534545898438. The direct query distinguished the two.

**Container query geometry and sizing (CSS-46, native API available)**

`layout_boxes` exposes offscreen geometry. With `SizeContainment::Inline` an absolute container around a 180 × 48 child measures 0 × 48. Hosts select query containers, evaluate conditions and detect cycles. [Inline layout and advanced typography](inline.md)

**Translucent gradient compositing (CSS-47, native API available, integration pending)**

Preserve floating-point RGBA through compositing with `PreciseFill`. The native `exact_alpha` test covers precision. Replay the legacy host measurements below with the original inputs.

In Ruvue's `tools/css-compat/background_stack.py`, inspect the 96 × 96 box starting at (208, 0). A transparent conic layer covers a uniform 50% red linear gradient over blue. Overflow is hidden, isolating this case from CSS-43. In both initial and restored captures, Chrome splits the pixels evenly between (128, 0, 127) and (127, 0, 127). Both software hosts produce only (128, 0, 127). Each comparison differs at 4,608 pixels with RGB MAE 0.1667. Removing the images restores exact blue.

Ruvue's `tools/css-compat/background_precision.py` distinguishes 50% from 128/255. Chrome paints solids at both values and gradients at 128/255 uniformly. Only the 50% gradient splits the red channel evenly, with or without the transparent layer. Shifting the origin by one pixel preserves the counts. Explicit `#ff000080` matches Chrome in both Rust and both script hosts. Keep the original 50% test. Ruvis 0.2.3 rounds interpolated stops to eight-bit Ink before premultiplication. Trace precision from CSS parsing through rasterization before choosing a fix.

Ruvue also reports a diagonal case in `tools/css-compat/linear_fields.py`. On a 96 × 64 box with a linear field from [1, 1] to [0, 0], the black-to-transparent mask differs at 17 pixels and the black-to-white background at 1,502. Peak channel error is one before and after restoration. Clearing the effect and using a horizontal mask both match. Check gradient geometry independently of alpha precision.

Ruvue's `tools/css-compat/layers.py --paired` compares both software hosts with Chrome in 96 × 96 regions. In each initial and restored frame the conic gradient differs at 1,356 pixels and the radial gradient at 679, with a peak channel error of one for both. The linear mask and removal frames match exactly. Keep these controls and check field evaluation separately from color quantization.

**File selection (CSS-48, partial)**

Windows desktop queues requests through `Wake::pick_files`. The callback receives the request ID and `Selected`, `Cancelled` or `Failed`. Other platforms currently report failure. The earlier audit counted 272 file-part diagnostics.

The trusted host checks user activation and manages path authorization, stale requests and focus restoration. Test single and multiple selections, filters, cancellation and owner teardown. Keep paths private to the host.

**Interactive range controls (CSS-49, partial)**

Use `Role::Slider`, `set_slider` and `on_slider_request` for range, value text and accessibility requests. The earlier audit counted 173 part diagnostics. Hosts implement interaction and appearance.

Verify focus, disabled state, track clicks, captured thumb drags, cancellation, arrow keys, Home/End, step rounding and clamping across horizontal, vertical and RTL cases. Compare assistive actions with keyboard and pointer results. Ruvue owns HTML value rules, part styling and input/change event timing.

## Desktop diagnostics and input boundaries

**Available.** After a successful frame, join `Scene::snapshot()` and `display_list()` to host IDs. Record physical `Draw.bounds` and `Draw.clip`, logical `layout_bounds`, `scroll_range` and `horizontal_range` separately. The snapshot contains visible primitives and semantic fields. It omits unmounted or fully culled content and can include sensitive editor values. Redact values before exporting. Compare the platform accessibility tree separately. On Windows an owned window can appear under its owner's UI Automation descendants. Filter matches by the nearest native window handle before invoking an action.

**Verified limits.** A clipped rectangle alone cannot establish accidental overflow. A scroll viewport, transformed content and an unexpectedly cropped control can have similar geometry. Compare against declared host visibility and overflow policy. Use `local_point` for pixel hit checks. For capture, establish thread DPI awareness before measuring the physical client rectangle. Record the capture method and scale. At 125% a capture-coordinate mismatch and a flex child exceeding its container are separate failure modes. Recheck a minimal layout with both client capture and scene output before assigning renderer responsibility.

**Input.** Windows desktop reads the system double-click interval and rectangle. Other hosts default to 450 ms and four physical pixels per axis. Both presses must target the same control. See [input capabilities](integration.md). The host maps event declarations and handles selection policy. Check focus, modifiers, text selection, drag cancellation and nested scrolling separately. A rejected template binding does not establish a native routing failure.

**Proposed checks.** Correlate bounded `Scene::trace` events, host state and binding updates, `set_render_timing(true)` statistics and presentation callbacks by window and frame. Count repeated presents separately. A click-to-visible-content measurement includes work outside the renderer. The host should serialize this data and flag missing expected IDs. Repeat at 1×, 1.25× and 2× with ordinary and maximized windows, then across monitors and platforms. Record backend, fonts and capture provenance. Offscreen success alone does not validate window presentation.

## File transfers and platform services

A scene can route a file list between sibling drop regions through `listen_drag_source` and `listen_drop`. A host must relay offers between independent scenes. Delivery transfers paths only. The application validates the destination and performs any filesystem changes.

Use `desktop::SystemClipboard` with `ui::Clipboard` and `Transfer::Files` for native file lists where supported. Read with `application/x-file-list`. Preserve platform errors and keep the clipboard alive on Linux. This interface has no native cut or move intent. Recycle bin operations, default application launch and shell icon lookup require separate platform services. Never substitute permanent deletion for an unavailable recycle operation.
