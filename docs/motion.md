# Transitions and animation clocks

[Documentation](README.md) · [简体中文](motion.zh-CN.md)

- `timer` and `animate` run on the UI thread. `tick` dispatches due work and skips missed timer periods. Animation progress uses elapsed time with a nominal 16 ms sampling interval. Removing the owner cancels all its clocks. Hosts may sleep until `deadline` or wait indefinitely when it returns `None`.

Use `set_clock_time(Some(now))` to provide a controlled time source during deterministic rendering. Advance the timestamp monotonically, call `tick` and render before reading the frame. Restore the live clock with `None`.

- `scene.transition(h, Transition::Opacity(0.), duration)?` returns a clock ID for `stop`. Targets include `Opacity`, `Transform` and solid panel `Color`. Retargeting replaces the previous clock for the same property. Interpolation defaults to linear. Use `transition_eased` for other curves. The final sample uses the exact target. Desktop schedules ticks automatically. Headless callers render after `tick`. Disposal retires owned clocks.

For synchronized starts, save `let saved = scene.clock_time();`. If it is `None`, pin one host timestamp with `scene.set_clock_time(Some(now))`. Start all tracks, then call `scene.set_clock_time(saved)` even on error. An existing virtual clock takes precedence.

## Width transitions

Read the current width before applying a new target style. When both endpoints are percentages, use `sampled_width_percent(h)` and pass the fraction to `transition_width_percent(h, from, duration, ease)` after applying the target. A fraction of 0.25 means 25%. Each frame uses the current containing block, even after a resize.

For other units, call `resolved_width(h)` to refresh layout without painting, then read `sampled_width(h)` for the box-sizing-aware starting value. Apply the target style and call `transition_width(h, from, duration, ease)`. The measured endpoint stays fixed until the last sample restores the target dimension. Both methods replace the current width clock without interrupting height. To cancel without starting a replacement, call `stop(clock)` before applying the new style.

## Repeating motion

`loop_translate_x(h, from, to, duration, ease)` uses fractions of the current width. `loop_opacity(h, [start, middle, end], duration, ease)` eases each half of the cycle. The clock samples elapsed time modulo the duration, including after skipped frames. For deterministic playback set the start with `set_clock_time(Some(start))` and tick at absolute sample times. Use `stop(id)` to retain the last sample and restore the desired static values with `set_translate_x_fraction` and `set_opacity`.

`ui::prefers_reduced_motion()` reads the Windows desktop client-area animation setting. Other builds and unavailable settings return false. Hosts decide which animations to replace or stop.

## Height and easing

- `height-transition` revision 1 provides `resolved_height(h)?` for layout-only border-box measurement and `sampled_height(h)` for the current height dimension. To animate to natural size, save the sample, apply the destination style, then call `transition_height(h, from, duration, easing)?`. The last frame restores the destination dimension, including auto. `Transition::Height(px)` targets an explicit height. Use the same increasing instants for `set_clock_time(Some(now))` and `tick(now)` during deterministic playback. Set the override to `None` for real-time scheduling.
- `Easing::CubicBezier(x1, y1, x2, y2)` solves the time coordinate before sampling the output. Both x coordinates must lie in [0, 1].

## Multi-track animation

`motion-tracks` revision 1 schedules typed channels on the scene clock. Existing timers, transitions and loops remain available.

Hosts can check `package.metadata.ruvis.capabilities.motion-tracks` in the crate manifest before generating code. Revision 1 requires the `ui` feature. Missing metadata does not establish support.

- The host resolves CSS, cascading, missing endpoints, reduced-motion policy and reversal shortening. Ruvis receives typed property tracks. Each key carries a normalized offset, value and outgoing easing. The host maps CSS timing keywords to standard cubic Bézier control points.
- `Scene::play_motion` accepts an owner, a slice of `MotionTrack` and shared `MotionTiming`, returning a `ClockId` on success. Validate the entire request before mutation. Reject duplicate property tracks within one request. Sample and replace only overlapping properties at one timestamp. A failed request preserves every previous track. The old ID still addresses all surviving tracks.
- `Scene::sample_motion` evaluates at the current scene timestamp, including between ticks. A `MotionSample` contains the phase and, for each surviving property, the zero-based segment index, segment-local linear progress, eased progress and typed value. Reversal shortening uses the interrupted track's timing function output. Cancellation either freezes the current sample or restores the latest underlying style.
- Use monotonic elapsed durations with integer nanosecond boundaries. A wake-up interval never defines progress. At an interior key the next segment starts at zero. The final endpoint belongs to the last segment at one. Zero duration applies the endpoint immediately.
- Resolve each translation axis as logical pixels plus a fraction of the current untransformed border-box dimension. Preserve unwrapped radians and independent scale factors. Compose individual translation, rotation and scale before the ordered transform list around the resolved origin, centered by default. Use the same sampled transform for rendering, hit testing and old/new damage bounds.

### Timing and precedence

`MotionTiming` combines a signed nanosecond delay, iteration duration, nonnegative iteration count (including fractions and positive infinity), direction, fill and layer. Playback defaults to one forward pass with forwards fill. Higher layers win only while contributing. Same-layer replacement is per property. Expand box shorthands before mixing them with individual sides.

`pause_motion` excludes paused time. `update_motion` retains the start and pause state. Completed clocks remain sampleable without scheduling wakes. Cancellation, full replacement or owner removal makes sampling return `None`. Use `presented_motion` to inspect the last applied time across a slow presentation.

Read explicit underlying values with `motion_base`. Auto sizes and absent transforms return `None`. Send style updates through `set_motion_base` and clear independent transforms with `clear_motion_transform`. The ordinary opacity setter updates the base. The transform list temporarily replaces the static transform set by `set_transform`. Individual translate, rotate and scale compose outside that list. `Freeze` writes the winning sample to the base, while `Restore` leaves the base unchanged. Other contributing layers still win after cancellation.

### Channels and rendering limits

- Text foreground, panel fill, three-stop linear backgrounds, clockwise border colors starting at the top, uniform radius and outer shadow lists use native paint primitives. Transform functions must match in kind and order. Matrices interpolate coefficient by coefficient.
- Sizes, insets, gaps, padding and margins update layout. Pure percentages remain relative. Mixed lengths resolve against the last parent box. Use the width and height transitions above for natural sizes.
- `Path` interpolates corresponding contours with matching closure and cubic counts using winding fill. `OffsetPath` travels by adaptive polyline arc length with optional tangent rotation. Positions are displacements from the original pivot. Closed paths wrap and open paths clamp.
- Solid leaf panels support direct GLES inverse mapping. Rotated rectangles share coverage vertices with software. Complex transformed subtrees and unsupported effects can still trigger desktop software fallback. Check `gpu_renderer` and `gpu_fallback`.

Run `cargo run -p ruvis --features desktop --example motion` for a live window. On Windows use `desktop,gles` and pass the current decimal adapter LUID after `--`. The example starts playback after the initial frame and enables diagnostic readback. Run the ignored `angle_motion_frames` test in `motion_tracks` explicitly with an optional `RUVIS_TEST_LUID` to select the adapter.

A deadline wakes the scene. All running tracks sample the same timestamp, including when only a shorter track reaches its endpoint. Completed and paused tracks retain their last applied time. A five-track desktop check verified elapsed times, endpoints, segment indices, opacity, rotation and scale across 73 software frames and 65 Intel ANGLE D3D11 frames. This check measures animation state, not pixel equality.

### Fractional placement and path coverage

For a cubic motion path, subdivide to estimate arc length, then evaluate the curve and its tangent at the interpolated parameter. Solid panels with fractional translations share the device-space coverage fringe across software and GLES. Straight triangular fills use oriented edge distances when the interior can accommodate the antialiasing fringe. Curves and degenerate triangles retain the general path rasterizer.

Use `MotionValue::DiscreteGradient` on either endpoint to switch images at eased progress 0.5. Two `Gradient` endpoints interpolate continuously. Enable `Scene::set_gradient_dither` for ordered RGB dithering in device space. `Scene::set_compositor_opacity` truncates animated alpha to eight bits at presentation. Static opacity and sampled motion values keep their precision. Both options default to off.

The two-theme browser comparison matches all 96 regions across 16 frames, including triangle morphs and subpixel shadows. The independent 96 × 32 gradients match across five tracks and six timestamps. The dithered path follows [Ganesh linear layout](https://github.com/google/skia/blob/main/src/gpu/ganesh/gradients/GrGradientShader.cpp#L1108-L1119) for pixel-center ties before stop selection and uses the shared mesh quantizer.

### Shared verification vectors

Use linear easing unless specified. Compare intermediate values and rendered frames on a controlled clock and live software and GLES windows. Record actual timestamps and renderer identity.

| Input | Expected sample |
| --- | --- |
| Rotate 0 to one turn in 1 s | At 250 ms the angle is π/2. At 1 s it is 2π. |
| Opacity 0 to 1 in 1 s | At 500 ms opacity is 0.5. |
| Opacity 0, 1, 0 at 0%, 30%, 100% in 1 s | At 300 ms segment 1 starts at 0 with value 1. At 650 ms the value is 0.5. |
| Translate 0 to 20 px in 200 ms, reverse at 80 ms | Start the return at 8 px with eased progress 0.4 on the interrupted segment. A first linear reversal takes 80 ms. |
| Scale 0.8 to 1 and opacity 0 to 1 in 200 ms | At 100 ms scale is 0.9 and opacity is 0.5. Replacing opacity leaves scale on the original ID. |

Also check both sides of each boundary at ±1 ns, skipped ticks, nonlinear reversal, resize during percentage translation, invalid replacement, both cancellation modes, hiding, removal and reduced motion.

[Painting, clipping and effects](style-api.md) · [Desktop event loop and windows](desktop.md)
