# Painting, clipping and effects

[Documentation](README.md) · [简体中文](style-api.zh-CN.md)

Set the panel fill with `Visual::Panel`. `Ink::Rgb` uses 0xRRGGBB and `Ink::Rgba` uses 0xRRGGBBAA. Layout owns border widths. `Decoration` supplies color, radii in top-left, top-right, bottom-right, bottom-left order and an optional shadow.

## Layers and outlines

`set_box_shadows` takes outer shadows in front-to-back order. Pass an empty slice to restore `Decoration::shadow`. Shadows extend paint damage without changing the hit area. `set_outer_outline` grows outward from the border box. `set_inset_outline` draws inward. Clear either with `None`. Keep a visible focus indicator when replacing the default ring.

`scene.set_z_index(h, level)?` accepts a signed 32-bit level. Higher siblings paint later, ties use insertion order and each subtree travels together. Children stay above the parent background. The active popup stays on top. The root rejects levels. Geometry stays unchanged. Hit tests scan the display list backwards and Tab follows display order. Only parents with nonzero child levels require a temporary sorted list. Stacking allocates no extra pixel surfaces.

## Composition and animation

- `scene.set_gradient(h, Some(LinearGradient { start: [0., 0.], end: [1., 0.], from: Ink::Accent, to: Ink::Rgb(0) }))?` defines two distinct endpoints in local border-box fractions. Colors interpolate with premultiplied alpha and clamp beyond either endpoint. Pass `None` to restore the underlying solid fill.
- `scene.set_opacity(h, 0.5)?` blends the subtree and shadow once. Values range from zero to one. Transparent nodes remain interactive. Backdrops use four bytes per damaged pixel with a simultaneous limit of 128,000,000 bytes. Excess returns `Error::Surface`. Read peak snapshot payload via `Stats::composition_bytes`.
- `scene.set_transform(h, Affine { scale: [1., 1.], degrees: 15., translate: [8., 0.] })?` scales and rotates clockwise around the node center, then translates in logical pixels. Descendants inherit the transform. Layout stays unchanged. Negative scale reflects. Singular transforms suppress drawing and hits. `bounds` gives a physical axis-aligned envelope. Use `local_point(h, x, y)` for precise clipped hits in local physical pixels. Transformed layers use bilinear sampling. Enlarged labels use up to 4× raster density within the surface budget. Rotated panels use filtered edge coverage.

## Radial alpha masks

`Scene::set_radial_mask(handle, Some(mask))` masks the whole painted subtree within its border box. Use `None` to clear it. Layout and hit testing stay unchanged. The software and GLES compositors multiply the mask by the rounded clip and group opacity. Native child windows do not participate.

`RadialMask` uses a fractional border-box `center` measured from the top left plus signed logical pixel `offset`. The two `radii` must be nonnegative and strictly increasing in logical pixels. The two `alpha` values are in [0, 1]. Alpha varies linearly between stops and stays constant outside them. For a transparent center inset from the bottom right, use `center: [1., 1.]`, negative offsets and `alpha: [0., 1.]`.

## Rounded child clipping

Call `Scene::set_clip_children(h, true)` to clip descendant drawing and pointer hits to the padding box on both axes. The clip stays fixed during scrolling. The parent paints its own background, border and scrollbars separately. Pass `false` to restore the existing overflow policy.

Corners use `Decoration::radii` in top-left, top-right, bottom-right, bottom-left order, falling back to the panel radius. The inner radius subtracts the larger adjacent border width. Unequal borders use circular inner corners. Software and GLES combine coverage before quantization for a single solid fill and isolate complex content as a group. Existing transform and native child window limitations apply.

## Background gradients

`Scene::set_background_gradient(h, Some(BackgroundGradient { start, end, stops }))` draws a three-stop linear gradient over the current panel color. Endpoints are relative to the border box. Stop positions must increase strictly within [0, 1]. Colors interpolate in premultiplied space. Transparent stops reveal the panel color. The two gradient setters share one slot. Pass `None` to return to the solid fill.

## Inset shadows

`Scene::set_inset_shadow(h, Some((spread, ink)))` paints one zero-offset, zero-blur shadow inward from the rounded padding edge. Spread is a nonnegative logical length. The shadow leaves layout and hit testing unchanged. Descendant content, inset outlines and keyboard focus indicators paint above it. Use `None` or zero spread to clear the shadow independently of outer shadows and outlines.

For a stack of inset shadows call `set_inset_shadows(h, &[(spread, ink), ...])`. The first entry paints on top. An empty slice clears the stack.

## Coverage

- Rounded panels apply coverage to premultiplied color and alpha before blending. Miter joins use local distances to the border edges. GPU rasterizers can round fractional coverage differently at shared edges. Pixel equality must be evaluated against a specific backend, scale and font configuration.
- `box-shadows` revision 1 adds `set_box_shadows(h, &[front, back])?`. The first outer shadow is foremost. An empty slice restores `Decoration::shadow`. Software and GLES approximate Gaussian coverage along the local edge normal, with sigma equal to half of the blur radius. Corners can differ from a full two-dimensional convolution. The software renderer filters a reduced coverage mask for large uniform rounded shadows when the box has room for a stretchable center. GLES keeps the analytic approximation. The results can differ at individual pixels.

[Transitions and animation clocks](motion.md) · [Layout, sizing and overflow](layout.md)
