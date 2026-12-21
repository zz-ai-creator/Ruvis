# Native style and typography

[Architecture](architecture.md) · [简体中文](style-typography.zh-CN.md)

The host resolves selectors, inheritance, relative units and font settings. Ruvis consumes logical lengths, typed OpenType tags and final colors. The scene contract advertises `outline-offset`, `tab-boundary` and `typography` at revision 1.

## Outline geometry and keyboard traversal

`set_outer_outline` stores the stroke width and ink. `set_outline_offset` stores a signed gap independently. Reset the gap to zero when removing the style. The default is flush. An offset of minus the width places the stroke inside. The inward gap is limited to half the shorter side. The outer contour expands by the sum of gap and width, with square corners preserved and curved radii normalized. Software and GLES use the same contour, ancestor clip and transformed damage bounds. Changing the gap repaints old and new extents without changing layout or hit areas.

`set_tab_boundary` selects a traversal policy. `Cycle` wraps, `Stop` keeps the current endpoint, and `Exit` clears focus. After dispatching Tab, consume `take_tab_exit()` to hand focus to the host. `Some(true)` is Shift+Tab. A subsequent Tab with no focus starts from the corresponding end. Modal scopes always wrap. This policy does not move OS focus by itself.

## Font family resolution

Ruvis preserves the requested family order. Each generic occupies its own position in the stack. When the platform has no separate mapping for `ui-sans-serif`, Ruvis uses the `system-ui` mapping. Linux and macOS use Fontique's platform mappings. Browser hosts must supply their fonts.

On Windows, `system-ui` prefers the non-client message font and then the UI language's recommended interface font. The language's modern document font supplies `sans-serif`. Ruvis caches these preferences at first use, skips unavailable families and retains Fontique's fallback candidates. Restart after changing system preferences. DirectWrite matches missing weights against the resolved family for plain and inline text. Font selection and glyph advances depend on installed faces and may differ from browser preferences.

## Shaping and painting

```rust
scene.set_typography(label, Typography {
    letter_spacing: 0.5,
    features: vec![(*b"kern", 1)],
    variations: vec![(*b"wght", 575.0)],
})?;
```

Use printable four-byte tags and finite values. Pass `Typography::default()` to reset. Settings apply to the entire text node, including styled runs. The caller resolves font selection separately. Fonts without a requested axis cannot synthesize it. Explicit optical size overrides automatic optical sizing. Logical spacing scales at paint time. Parley shapes measurements, line breaks, ellipsis and visible glyphs with the same settings. Metric and shape caches distinguish all settings. Changing them invalidates layout, float flow and cached glyph positions. Editors share shaping parameters and maintain their own caret and history. See [Inline layout and advanced typography](inline.md).

A text node uses layout border widths and `Decoration.border` or `set_border_colors` for its box. Both renderers paint the border before the glyphs over a transparent interior. Use `set_button_theme` for default button paint. `set_native_appearance` covers checkbox, radio and progress indicators. An affine translation affects drawing and inverse hit testing while the logical layout box stays fixed.

On GLES, a plain translated label can use a cached CPU-rasterized text layer. The GPU samples the translated quad bilinearly, clamps reads to the atlas entry and paints the border directly. This path requires a single atlas entry, unit opacity and no editor, focus ring, outer outline, shadow, mask or child clipping. Unsupported combinations retain the existing desktop software fallback. Offscreen ANGLE reports an error instead of silently changing backends.

## Implementation and verification plan

| Stage | Independent verification |
| --- | --- |
| P0-1 | Test signed offsets, old damage, asymmetric corners, clipping and clearing at 1× and 2×. |
| P0-2 | Exercise forward and reverse traversal, a single stop, two controls and modal containment. |
| P0-3 | Run software and ANGLE outlines and compare the unchanged Chrome fixtures. |
| P1-1 | Compare positive and negative spacing, intrinsic width and reset at multiple scales. |
| P1-2 | Toggle kerning on the same Inter Variable string and compare advances. |
| P1-3 | Change the weight axis and verify both resolved face and advance. |
| P1-4 | Check four border colors, rounded corners, default button states and dynamic clearing. |
| P1-5 | Translate a label fractionally and check painted edges, local coordinates and hit targets. |

Run `cargo test --locked -p ruvis --features ui --lib --test composition`. On a Windows ANGLE host, repeat the ignored `outer_outline_angle`, `label_box_angle` and `fraction_shift_angle` tests with the ANGLE libraries beside the executable. Reject fallback.

The independent host reproduction in Ruvue’s `tools/css-compat/DIFFERENCES.md` centers a 160 × 40 button in 320 × 160. At 1×, a 2px outline with a 2px gap paints rows 56–57 at x = 110, leaving 58–59 clear. The original 38 frames exposed five offset failures and one boundary failure. Check a second Tab separately from pointer blur. Keep the original thresholds and report full pixel differences separately.
