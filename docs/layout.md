# Layout, sizing and overflow

[Documentation](README.md) · [简体中文](layout.zh-CN.md)

Use the Taffy types re-exported from `ruvis::ui::taffy`. The host resolves selectors, variables and the cascade. Apply the resulting `Style` to the node.

## Layout axes and grid placement

Check `("layout-axes", 1)` in `CAPABILITIES`. Pass Taffy 0.16.1 styles directly to `Scene::append` or `Change::Layout`.

- Set `box_sizing` to content or border box. Use `border` for independent left, top, right and bottom widths. Both software and Skia Vulkan use the same inset geometry. Unequal rounded edges use circular inner corners reduced by the larger adjacent width.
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

Ordinary layout edges snap in logical coordinates before device scaling. This keeps a nine-unit gap between equal flex items at fractional boundaries. Transforms, sub-unit lines and viewport bounds retain conservative coverage. Glyph advances retain fractional precision. For each line, round the ascent and descent in logical pixels, add the floored half of the remaining leading to the ascent, then snap the absolute baseline to device pixels. Labels and multiline text share this rule across measurement, software drawing and Skia Vulkan. Carets and selections follow the full line box.

[Scrolling and virtual lists](lists.md) · [Text layout and glyph rendering](text.md) · [Painting, clipping and effects](style-api.md)
