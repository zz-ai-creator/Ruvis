# Transitions and animation clocks

[Documentation](README.md) · [简体中文](motion.zh-CN.md)

- `timer` and `animate` run on the UI thread. `tick` dispatches due work and skips missed timer periods. Animation progress uses elapsed time with a nominal 16 ms sampling interval. Removing the owner cancels all its clocks. Hosts may sleep until `deadline` or wait indefinitely when it returns `None`.

Use `set_clock_time(Some(now))` to provide a controlled time source during deterministic rendering. Advance the timestamp monotonically, call `tick` and render before reading the frame. Restore the live clock with `None`.

- `scene.transition(h, Transition::Opacity(0.), duration)?` returns a clock ID for `stop`. Targets include `Opacity`, `Transform` and solid panel `Color`. Retargeting replaces the previous clock for the same property. Interpolation defaults to linear. Use `transition_eased` for other curves. The final sample uses the exact target. Desktop schedules ticks automatically. Headless callers render after `tick`. Disposal retires owned clocks.

## Width transitions

Read the current width before applying a new target style. When both endpoints are percentages, use `sampled_width_percent(h)` and pass the fraction to `transition_width_percent(h, from, duration, ease)` after applying the target. A fraction of 0.25 means 25%. Each frame uses the current containing block, even after a resize.

For other units, call `resolved_width(h)` to refresh layout without painting, then read `sampled_width(h)` for the box-sizing-aware starting value. Apply the target style and call `transition_width(h, from, duration, ease)`. The measured endpoint stays fixed until the last sample restores the target dimension. Both methods replace the current width clock without interrupting height. To cancel without starting a replacement, call `stop(clock)` before applying the new style.

## Repeating motion

`loop_translate_x(h, from, to, duration, ease)` uses fractions of the current width. `loop_opacity(h, [start, middle, end], duration, ease)` eases each half of the cycle. The clock samples elapsed time modulo the duration, including after skipped frames. For deterministic playback set the start with `set_clock_time(Some(start))` and tick at absolute sample times. Use `stop(id)` to retain the last sample and restore the desired static values with `set_translate_x_fraction` and `set_opacity`.

`ui::prefers_reduced_motion()` reads the Windows desktop client-area animation setting. Other builds and unavailable settings return false. Hosts decide which animations to replace or stop.

## Height and easing

- `height-transition` revision 1 provides `resolved_height(h)?` for layout-only border-box measurement and `sampled_height(h)` for the current height dimension. To animate to natural size, save the sample, apply the destination style, then call `transition_height(h, from, duration, easing)?`. The last frame restores the destination dimension, including auto. `Transition::Height(px)` targets an explicit height. Use the same increasing instants for `set_clock_time(Some(now))` and `tick(now)` during deterministic playback. Set the override to `None` for real-time scheduling.
- `Easing::CubicBezier(x1, y1, x2, y2)` solves the time coordinate before sampling the output. Both x coordinates must lie in [0, 1].

[Painting, clipping and effects](style-api.md) · [Desktop event loop and windows](desktop.md)
