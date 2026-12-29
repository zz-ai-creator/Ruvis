# Layer effects and persistent overlays

> Skia composites filters, masks and group opacity. See [known differences](skia-migration.zh-CN.md).

[Vulkan setup](skia-gpu.md) · [Historical GPU effects](gpu-effects.md)

Probe `layer-effects = 1` and `top-layer = 1` separately. The host resolves CSS, state and dismissal policy. Scene accepts logical pixels, colors, layer order and handles.

## Implementation sequence and data flow

1. Pass front-to-back shadows to `set_inset_shadow_layers`. Paint in reverse, clipping to the rounded padding edge. Translate the hole, shrink it by signed spread, blur with sigma equal to half the blur value and invert the coverage. An empty slice clears the stack. The old setter keeps its nonnegative spread contract.
2. Use `set_precise_layers` to add bottom-first backgrounds above byte fills and under content. Supply straight sRGB and alpha in [0,1]. Premultiply before interpolation and dither RGB at device positions when converting the background stack to bytes. Round alpha separately. Use 2–256 nondecreasing unit offsets, including hard stops. Repetition uses the first-to-last interval. Conic angles are clockwise turns from positive X in local physical space. Legacy fields retain normalized coordinates. The optional floating mask multiplies the byte mask. None clears only the precision stack.
3. Choose `Effect::GaussianBlur(sigma)` for Gaussian filtering. Backdrop blur samples beyond the box and changes the backdrop inside it.
4. Each `LayerStyle.filters` entry consumes the previous result, including color matrices, linear channel transfers and alpha shadows. Shadow blur is twice sigma. Expand sampling bounds cumulatively within ancestor and viewport clips. Limit chains to 16 filters, nesting to four and the outer surface to 8,388,608 pixels with lower limits at depth. A blurred inset mask can occupy up to 16,777,216 pixels. Oversize allocations return errors.
5. `set_outline_pattern` chooses Solid, Dotted or Dashed on a rounded centerline using the existing offset, width and ink. Hit geometry stays unchanged. The host resolves system colors.
6. `set_top_layer(h,true)` projects the mounted box into absolute viewport layout and restores logical ownership after layout. Paint, hit testing and geometry bypass original ancestor clips and transforms. Promotion order defines stacking below transient popups. Pass false to restore flow. Removal unregisters the handle. The host manages Escape, outside presses, focus and cancellation. Scene roots, flattened wrappers and transient popup roots cannot be promoted.
7. Compare the same scene on Skia CPU and desktop Vulkan. Keep explicit GPU readbacks separate from submission timings.

## Verification

Follow the [browser setup](web-settings.md) to activate Emscripten for the Skia CPU check. On Windows, run the native example without an argument for CPU or supply a decimal DXGI LUID for [Vulkan](skia-gpu.md).

```sh
cargo test -p ruvis --features skia-gpu --test effects2
cargo run -p ruvis --release --features skia-gpu --example effect_matrix
python -B tools/effect_matrix.py <chrome>
```

> **Historical results.** The figures below refer to the original builds. Current checks use [desktop Skia CPU or Vulkan](skia-gpu.md) and [browser Skia CPU](web-settings.md).

The browser check needs Python, Playwright and Pillow. On Windows x64 with Chrome 159.0.8154.108 reporting Intel UHD ANGLE D3D11, the three 96×96 regions for Gaussian blur, backdrop blur and no effect matched CSS screenshots pixel for pixel. The full regions exercise transparent foreground boundaries and opaque backdrop edge extension.

In the 192×128 Release animation, all 12 desktop and 12 browser frames matched the respective software RGB outputs. Median over 11 warm frames was 14.642 ms for desktop software, 15.420 ms for ANGLE including validation readback, 14.1 ms for browser software and 14.4 ms for WebGL2 submission excluding asynchronous verification readback. Upload was 67,728 B initially and 2,900 B at the warm median. This measures hybrid cost and establishes neither acceleration nor universal CSS parity. Desktop used the default adapter. The browser renderer string identifies only the browser device.
