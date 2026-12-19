# Native style API

[Documentation](README.md)

[简体中文](style-api.zh-CN.md)

Enable `ui`, import `ruvis::ui` and check `CAPABILITIES.contains(&("native-style", 1))`. Existing constructors and Change variants remain usable. Apply layout and visual changes as usual, then setters before render.

- Hide with Style.display = taffy::Display::None via Change::Layout. Restore original Style. Descendants clip to ancestor boxes by default. For overflow hidden use default clipping. For automatic vertical scrolling use scene.set_scroll_y(h, true)? and set Style.overflow.y to taffy::Overflow::Scroll with zero scrollbar width. Pass false to remove auto scrolling. Existing scroll_range, scroll_to and wheel.
- Ink::Rgba(u32) packs 0xRRGGBBAA. Use Visual::Panel(ink, 0.) for a decorated panel. Set each width once in Style.border for both layout and painting.
- Exact signatures (all structs Clone + Debug + Default + PartialEq, Shadow and ControlState also Copy). All lengths logical px.

```rust
pub struct Decoration {
    pub radii: [f32; 4], // TL TR BR BL
    pub border: Option<Ink>,
    pub shadow: Option<Shadow>,
}
pub struct Shadow { pub x:f32, pub y:f32, pub blur:f32, pub spread:f32, pub color:Ink }
pub enum TextAlign { Left, Center, Right }
pub struct TextStyle {
    pub families: Vec<String>,
    pub line_height: Option<f32>,
    pub align: TextAlign, // Left (default), Center, Right
    pub wrap: bool, // default false
    pub ellipsis: bool, // single line only
}
pub struct ControlState { pub hover:bool, pub pressed:bool, pub focus_visible:bool, pub disabled:bool }
pub enum Appearance { Light, Dark } // Copy, default Light
impl Scene {
    pub fn set_scroll_y(&mut self,h:Handle,enabled:bool)->Result<(),Error>
    pub fn set_decoration(&mut self,h:Handle,value:Decoration)->Result<(),Error>
    pub fn set_text_style(&mut self,h:Handle,value:TextStyle)->Result<(),Error>
    pub fn set_disabled(&mut self,h:Handle,disabled:bool)->Result<(),Error>
    pub fn control_state(&self,h:Handle)->Result<ControlState,Error>
    pub fn pointer_move(&mut self,x:i32,y:i32)
    pub fn pointer_leave(&mut self)
    pub fn appearance(&self)->Appearance
    pub fn set_appearance(&mut self,value:Appearance)
}
```

Use Visual::Text with set_text_style. Register eligible nodes with control. Read state and appearance from the frame callback. Desktop tracks system appearance, headless clients can inject it. Explicit light/dark overrides are client policy.

## Scope and defaults

- Use `Position::Relative` or `Absolute` for signed insets. Static items ignore offsets. Render before reading geometry or routing input. Hidden nodes retain handles and leave focus traversal. Descendants clip to rectangular ancestor bounds by default. Automatic scrolling supports downward overflow and excludes manual and virtual viewports. Prevent flex shrink on content intended to overflow.
- Use a panel parent and a separate text child for combined content. The four radii clamp at half the shorter side. The four sides share one ink by default. Each panel supports one outer shadow. Blur uses smooth distance falloff. A fully clipped panel has no shadow. Panel alpha affects its paint only.
- Text uses the first available exact family or generic `sans-serif`, `serif`, `monospace`, then system glyph fallback. Normal line height uses the shaped font metrics. On Simplified Chinese Windows, the implicit family prefers Microsoft YaHei. Wrapping breaks long words at glyph boundaries. Single-line ellipsis preserves grapheme boundaries and draws nothing if the mark cannot fit. Combining wrap and ellipsis returns `Error::Invalid`. Text options target labels. Editors have separate metrics.
- Interaction flags are read on demand. Disabled controls retain semantics and reject activation. Headless appearance starts light. Desktop reads the window theme at creation and on theme changes. Apply colors in the client. Style setters operate individually outside `apply`.

## Frame callbacks and sibling stacking

`desktop::run_with_frame` runs `before_render: impl FnMut(&mut Scene) + 'static` after window resize and before layout and paint. Read input and appearance and write styles for this frame. Geometry still reflects the previous layout. The callback does not schedule another frame. Only a successful presentation triggers `on_present`. Run `cargo run --features desktop --example frame` to verify pointer and keyboard focus changes.

`scene.set_z_index(h, level)?` accepts a signed 32-bit level. Higher siblings paint later, ties use insertion order and each subtree travels together. Children stay above the parent background. The active popup stays on top. The root rejects levels. Geometry stays unchanged. Hit tests scan the display list backwards and Tab follows display order. Only parents with nonzero child levels require a temporary sorted list. Stacking allocates no extra pixel surfaces.

## Composition and animation

- `scene.set_gradient(h, Some(LinearGradient { start: [0., 0.], end: [1., 0.], from: Ink::Accent, to: Ink::Rgb(0) }))?` defines two distinct endpoints in local border-box fractions. Colors interpolate with premultiplied alpha and clamp beyond either endpoint. Pass `None` to restore the underlying solid fill.
- `scene.set_opacity(h, 0.5)?` blends the subtree and shadow once. Values range from zero to one. Transparent nodes remain interactive. Backdrops use four bytes per damaged pixel with a simultaneous limit of 128,000,000 bytes. Excess returns `Error::Surface`. Read peak snapshot payload via `Stats::composition_bytes`.
- `scene.set_transform(h, Affine { scale: [1., 1.], degrees: 15., translate: [8., 0.] })?` scales and rotates clockwise around the node center, then translates in logical pixels. Descendants inherit the transform. Layout stays unchanged. Negative scale reflects. Singular transforms suppress drawing and hits. `bounds` gives a physical axis-aligned envelope. Use `local_point(h, x, y)` for precise clipped hits in local physical pixels. Transformed layers use bilinear sampling. Enlarged labels use up to 4× raster density within the surface budget. Rotated panels use filtered edge coverage.
- `scene.transition(h, Transition::Opacity(0.), duration)?` returns a clock ID for `stop`. Targets include `Opacity`, `Transform` and solid panel `Color`. Retargeting replaces the previous clock for the same property. Interpolation defaults to linear. Use `transition_eased` for other curves. The final sample uses the exact target. Desktop schedules ticks automatically. Headless callers render after `tick`. Disposal retires owned clocks.
- Use `scene.logical_size()` for client breakpoints. After resize, retired damage intersects the new surface before merging and presentation.

## Layout axes and grid placement

Check `("layout-axes", 1)` in `CAPABILITIES`. Pass Taffy 0.16.1 styles directly to `Scene::append` or `Change::Layout`.

- Set `box_sizing` to content or border box. Use `border` for independent left, top, right and bottom widths. Both software and GLES use the same inset geometry. Unequal rounded edges use circular inner corners reduced by the larger adjacent width.
- Set `grid_auto_rows` and `grid_auto_columns` for implicit tracks. Both dense flows use Taffy placement. Supply `grid_template_areas` with one-based start and exclusive end lines, plus `grid_template_column_names` and `grid_template_row_names` indexed by line. Use `GridPlacement::NamedLine(name, 0)` for a bare area or line name. A positive occurrence explicitly selects a line.
- Use `Display::Block`, `contain` and baseline alignment for their Taffy layout semantics. Nonempty text leaves supply shaped first and last baselines. Other leaves use the layout fallback. Paint containment does not create a new compositor layer.
- Set each `overflow` axis independently. `Overflow::Scroll` reserves `scrollbar_width` in logical units. Child clipping excludes the reserved space. Enable visible overflow explicitly on the scene as well as in layout. Set `scene.set_scroll_axes(h, horizontal, vertical, bars)?` for automatic ranges. Both axes off removes the automatic viewport. Overlay indicators are optional and independent of the reservation. Manual ranges and virtual lists retain their own scrolling policy.

See [layout regressions](../crates/ruvis/tests/style.rs) for executable examples.

## Block flow and balanced lines

The `ui` feature enables Taffy's block, float and balanced flex layout. Use the same `Style` on creation and on `Change::Layout`. Check `("block-flow", 1)` and `("flex-balance", 1)` in `CAPABILITIES`.

- In a `Display::Block` container, set the child's `float` to `Float::Left`, `Right` or `None`. A subsequent block can clear the left, right or both floats with `Clear::Left`, `Right` or `Both`. Use `Clear::None` to reset. For inline wrapping around preceding floats, use a block label with wrapping enabled.
- The container's `taffy::TextAlign` places block children. `Auto` follows the writing direction. `LegacyLeft`, `LegacyRight` and `LegacyCenter` place boxes physically, including in RTL. Use the separate text style for glyph alignment.
- With `FlexWrap::Balance` or `BalanceReverse`, `flex_line_count` requests a minimum line count. Four 40-unit items in 120 units form two pairs instead of three items followed by one. A minimum of two still permits four lines at width 60. Reverse wrapping flips the cross axis. Ordinary wrapping uses the count for cross-axis measurement only. `NoWrap` stays on one line.
- The default count is one. Both `append` and `apply` reject zero with `Error::Invalid` before changing the scene. The count is a positive `u16`.

See [block and flex regressions](../crates/ruvis/tests/block_flow.rs) for exact bounds and live updates.

## Overflow, borders and text

- `scene.set_overflow_visible(h, x, y)?` allows descendant paint and pointer hits beyond the selected axes. Both flags default to false. The other axis clips at the padding edge. Outer clips, the viewport and explicit rounded masks still apply. Scrolling remains a separate setting. The capability is `visible-overflow` revision 1.
- `scene.set_border_colors(h, Some([top, right, bottom, left]))?` overrides the shared panel ink without changing widths or layout. Pass `None` to restore `Decoration::border`. At a join, both renderers blend adjacent colors by distance to the diagonal. The capability is `border-colors` revision 1.
- `Visual::Text` reports shaped first and last line baselines to layout, including top padding and border. `text_metrics` remains relative to the text content. This does not change the editor baseline. The capability is `text-baselines` revision 1. Matching baselines do not guarantee identical glyph coverage between font rasterizers.
- `scene.set_label_target(label, Some(target))?` forwards pointer actions from a registered `Role::Label` without adding a Tab stop. Pass `None` to unlink. The capability is `label-target` revision 1. Assign the target its accessible name separately. After key listeners decline an event, `button_key` consumes Enter on checkboxes, radios and switches and activates them on a matching Space release. The application owns checked state.

[Composition tests](../crates/ruvis/tests/composition.rs) exercise clips, color joins and mixed-size labels. [Input tests](../crates/ruvis/tests/application.rs) cover keyboard and pointer actions. The [float fixture](../crates/ruvis/tests/block_flow.rs) checks the line origins, changes of float side, full-width exclusion, text replacement and float removal.

## Label flow and rasterization

- With `float-text` revision 1, set `Display::Block` on both the container and its in-flow `Visual::Text` child. Set `TextStyle.wrap` to true. Each line uses the interval between the intersecting left and right float margin boxes. If the full width is excluded, the next line starts below the nearest blocking float. Lines regain the full width once clear. Layout, software and GLES share logical breaks and origins.
- This handles preceding sibling floats in one block. The label remains one hit target. Nested inline spans, inherited floats across formatting contexts and editable text flow are outside this contract. After rendering, `text_metrics(h, None)` reports the resulting first baseline, widest advance and block height. An explicit different width measures a standalone paragraph.
- On Windows, `directwrite-masks` revision 1 uses the file and face index from the shaped glyph. The CPU retains foreground coverage and GLES caches masks in an atlas. Both composite onto the current destination. Opaque, untransformed horizontal labels use RGB stripe masks through 48 physical pixels and grayscale above that size. Unsupported faces, color fonts, transformed text, translucent ink and unavailable native masks retain the portable path. Editors use their own rendering path.
- Rounded panels apply coverage to premultiplied color and alpha before blending. Miter joins use local distances to the border edges. GPU rasterizers can round fractional coverage differently at shared edges. Pixel equality must be evaluated against a specific backend, scale and font configuration.

## Offscreen ANGLE rendering

On Windows with the `gles` feature, `scene.render_angle() -> Result<Stats, String>` creates a surfaceless D3D11 context, renders a complete frame and synchronously reads it into `scene.pixels()`. Check `Stats::gpu_renderer` for the actual adapter. The executable needs the ANGLE DLL pair alongside it. Use the same event thread for active windows and captures. An unavailable device, a concurrent owner on another thread or an unsupported scene returns an error. This diagnostic call leaves the next frame fully invalidated. `scene.render()` continues to use software.

Square-cornered panels with four opaque, positive integer border widths and a nonempty interior use a GLES triangle mesh for independent side colors. Horizontal bands are painted first. The vertical sides interpolate signed distances from each trapezoid's centroid to its edges, with an outer strip for fractional coverage. Rounded, translucent or degenerate joins retain the analytic distance path. Retained framebuffers use top-down logical rows, with a vertical flip at presentation. Direct window surfaces keep their native orientation.

## Composite controls and inline measurements

- `composite-roles` revision 1 maps `Role::Tab(selected)`, `Role::TabList`, `Role::RadioGroup`, `Role::ProgressBar` and `Role::CheckboxMixed` to native accessibility roles. Supply progress text with `set_accessible_value`. Containers and progress indicators have no activation or focus action. A tab follows button activation. A mixed checkbox activates on Space release.
- `tab-stop` revision 1 provides `scene.set_tab_stop(h, enabled)?`. Every interactive control starts in sequential order. To implement roving focus, enable one member, exclude its peers and call `scene.dispatch(Input::Focus(h))` when navigation moves. The application owns arrow-key policy and selection. An excluded member remains available to the pointer and explicit focus. Tab and Shift+Tab continue from its display position.
- `fractional-advances` revision 1 keeps intrinsic text widths fractional through layout. Intrinsic boxes round advances up to the next 1/64 logical pixel. Glyph positions and `text_metrics` retain the original advances. After rendering, `scene.layout_bounds(h)?` returns the visible node’s absolute logical border box as `[x, y, width, height]`, including scrolling and popup placement before transforms. Fully clipped nodes return `None`. Use `bounds` for snapped physical drawing bounds. Adjacent labels share a snapped edge after their advances accumulate.

## Anchored overlays and disclosure

- `anchored-overlay` revision 1 adds `scene.anchored_overlay(owner, width, height, gap, visual, modal, side)?`. Render the owner first. Width, height and nonnegative gap are logical pixels. The panel prefers below the owner, or right when `side` is true. It flips to the opposite side when that gives more space, clamps to the viewport and recovers its requested size on resize. The panel owns its subtree until dismissal. Use `set_overflow_visible(panel, true, true)` to allow a child shadow beyond the panel. The viewport still clips the overlay.
- Escape via `Input::Cancel` and explicit dismissal restore the saved focus when available. Tab closes an independent overlay and continues sequential navigation. A modeless outside press can move focus to another control. `focus_preserving_modality(h)?` resolves pending layout and transfers focus without converting a pointer opening into keyboard navigation. Ordinary key presses restore keyboard modality before key listeners run.
- `menu-roles` revision 1 adds `Menu`, `MenuItem`, `MenuItemCheckbox(bool)`, `MenuItemRadio(bool)` and `Separator`. Set `set_focusable_disabled(h, true)?` before disabling a command to retain focus and key routing. Disabled commands never emit an activation. Set the group’s sequential focus order with `set_tab_stop`.
- `disclosure` revision 1 adds `set_has_popup(trigger, true)?`, `set_expanded(trigger, Some(open))?` and `set_controls(trigger, Some(panel))?`. Read the state with `has_popup`, `expanded`, `controls` or the frame snapshot. Removing a target clears its relation. The application updates expanded state.
- `height-transition` revision 1 provides `resolved_height(h)?` for layout-only border-box measurement and `sampled_height(h)` for the current height dimension. To animate to natural size, save the sample, apply the destination style, then call `transition_height(h, from, duration, easing)?`. The last frame restores the destination dimension, including auto. `Transition::Height(px)` targets an explicit height. Use the same increasing instants for `set_clock_time(Some(now))` and `tick(now)` during deterministic playback. Set the override to `None` for real-time scheduling.
- `box-shadows` revision 1 adds `set_box_shadows(h, &[front, back])?`. The first outer shadow is foremost. An empty slice restores `Decoration::shadow`. Software and GLES approximate Gaussian coverage along the local edge normal, with sigma equal to half of the blur radius. Corners can differ from a full two-dimensional convolution. The software renderer filters a reduced coverage mask for large uniform rounded shadows when the box has room for a stretchable center. GLES keeps the analytic approximation. The results can differ at individual pixels.
- `Easing::CubicBezier(x1, y1, x2, y2)` solves the time coordinate before sampling the output. Both x coordinates must lie in [0, 1].
- `focus_preserving_modality(h)?` transfers the most recent input modality. Clicking an already keyboard-focused trigger can retain its own indicator while opening a pointer-focused menu.
- Wrapping uses fractional content widths through paint. Small vector images use area sampling within a bounded temporary buffer.

## Nested overlays and field semantics

- `nested-overlays` revision 1 uses the anchor's layout ancestry to identify the parent. Use `anchored_overlay(owner, width, height, gap, visual, false, true)?` for a modeless side menu. Placement prefers the right, flips left when necessary and clamps to the viewport.
- `popup_parent()` returns the enclosing overlay of the top anchor. `dismiss()` and `Input::Cancel` pop one level. `dismiss_chain()` returns the number of dismissed layers, stopping at a separate stack or an enclosing non-independent overlay. Removing an ancestor disposes descendants first.
- A pointer press can return to a parent item or leave the menu chain. Tab and Shift+Tab exit the chain and traverse relative to restored focus, wrapping within the window. The host updates expanded state and binds each trigger to its own mounted target with `set_controls`. Removing a target clears its relation.
- `field-description` revision 1 adds `set_required(h, bool)?`, `required(h)`, `set_accessible_description(h, Option<String>)?` and `accessible_description(h)`. Snapshots and AccessKit expose description separately from name and value. Hosts resolve description references and implement validation.

See the [software benchmark](baseline.md).

## Radial alpha masks

`Scene::set_radial_mask(handle, Some(mask))` masks the whole painted subtree within its border box. Use `None` to clear it. Layout and hit testing stay unchanged. The software and GLES compositors multiply the mask by the rounded clip and group opacity. Native child windows do not participate.

`RadialMask` uses a fractional border-box `center` measured from the top left plus signed logical pixel `offset`. The two `radii` must be nonnegative and strictly increasing in logical pixels. The two `alpha` values are in [0, 1]. Alpha varies linearly between stops and stays constant outside them. For a transparent center inset from the bottom right, use `center: [1., 1.]`, negative offsets and `alpha: [0., 1.]`.

## Width transitions

Read the current width before applying a new target style. When both endpoints are percentages, use `sampled_width_percent(h)` and pass the fraction to `transition_width_percent(h, from, duration, ease)` after applying the target. A fraction of 0.25 means 25%. Each frame uses the current containing block, even after a resize.

For other units, call `resolved_width(h)` to refresh layout without painting, then read `sampled_width(h)` for the box-sizing-aware starting value. Apply the target style and call `transition_width(h, from, duration, ease)`. The measured endpoint stays fixed until the last sample restores the target dimension. Both methods replace the current width clock without interrupting height. To cancel without starting a replacement, call `stop(clock)` before applying the new style.

## Rounded child clipping

Call `Scene::set_clip_children(h, true)` to clip descendant drawing and pointer hits to the padding box on both axes. The clip stays fixed during scrolling. The parent paints its own background, border and scrollbars separately. Pass `false` to restore the existing overflow policy.

Corners use `Decoration::radii` in top-left, top-right, bottom-right, bottom-left order, falling back to the panel radius. The inner radius subtracts the larger adjacent border width. Unequal borders use circular inner corners. Software and GLES combine coverage before quantization for a single solid fill and isolate complex content as a group. Existing transform and native child window limitations apply.

## Background gradients and repeating motion

`Scene::set_background_gradient(h, Some(BackgroundGradient { start, end, stops }))` draws a three-stop linear gradient over the current panel color. Endpoints are relative to the border box. Stop positions must increase strictly within [0, 1]. Colors interpolate in premultiplied space. Transparent stops reveal the panel color. The two gradient setters share one slot. Pass `None` to return to the solid fill.

`loop_translate_x(h, from, to, duration, ease)` uses fractions of the current width. `loop_opacity(h, [start, middle, end], duration, ease)` eases each half of the cycle. The clock samples elapsed time modulo the duration, including after skipped frames. For deterministic playback set the start with `set_clock_time(Some(start))` and tick at absolute sample times. Use `stop(id)` to retain the last sample and restore the desired static values with `set_translate_x_fraction` and `set_opacity`.

`ui::prefers_reduced_motion()` reads the Windows desktop client-area animation setting. Other builds and unavailable settings return false. Hosts decide which animations to replace or stop.

## Inset shadows

`Scene::set_inset_shadow(h, Some((spread, ink)))` paints one zero-offset, zero-blur shadow inward from the rounded padding edge. Spread is a nonnegative logical length. The shadow leaves layout and hit testing unchanged. Descendant content, inset outlines and keyboard focus indicators paint above it. Use `None` or zero spread to clear the shadow independently of outer shadows and outlines.
