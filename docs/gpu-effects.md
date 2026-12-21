# Native GPU effects and composition

[简体中文](gpu-effects.zh-CN.md) · [Software and hybrid paths](effects.md)

Call `scene.set_gpu_effects(true)` on a GLES or WebGL2 Scene. The capability is `gpu-effects = 1`. Switching modes invalidates the frame. The default remains off. Software keeps its existing pixel algorithms. Deploy the matching WebGL host, shaders, WASM and ruvis-gles together.

## Architecture and implementation order

Scene owns drawing order and damage. The backend saves the destination rectangle before clearing the working framebuffer and rendering the subtree. Each filter samples a separate snapshot, avoiding framebuffer feedback. Intermediates use premultiplied RGBA8. Desktop upgrades the quad program on first use. WebGL2 shares the shader and instance layout.

| Stage | Implementation and checks |
| --- | --- |
| P3-1 | Use a small 2D Gaussian or separable passes. Extend backdrop edges and use transparent subtree boundaries. Restrict backdrop replacement to the clipped local box. Above 16 physical pixels of sigma use three box passes as an approximation. |
| P3-2 | Offset, spread and blur the inner contour, applying inset shadows back to front. Each drop shadow takes the preceding alpha and restores its source on top. |
| P3-3 | Submit linear, radial and conic stop intervals and masks. Precise angles account for physical aspect ratio. Legacy fields retain UV semantics. Dither in device space. |
| P3-4 | Place backgrounds behind children and run ordered filters. Apply color matrices to straight channels and premultiply again. Mask before compositing and apply group opacity to the result. |
| P3-5 | Reuse snapshots by nesting depth and constrain reads to active extents. WebGL bounds the pool at 32 million pixels. Desktop checks the isolation budget. Retain unchanged regions without full-frame hashing. |
| P3-6 | Union old and new extents, expanding connected dependencies to closure. Layout changes remain conservative. Editing the left of two disjoint 64×64 groups must damage only [14,14,90,90). |
| P3-7 | Preserve transparent premultiplied output. On Windows filter the private GPU copy of a same-adapter shared texture through the same subtree pipeline. |
| P3-8 | Validate pixels, adapter, fallbacks and transfers before timing the same animated scene. |

## Limits

Check `Stats::gpu_effect_passes`, `gpu_effect_fallback_pixels`, `gpu_fallback` and transfer counters together. Transformed groups, rounded clipping, separate radial masks, non-SourceOver blending and patterned outlines may still require software replay on opaque targets. Unsafe replay on transparent or external targets and exhausted budgets can return errors. Text and images may still use atlases. Fixture parity does not imply pixel identity across arbitrary CSS effects.

## Reproduction

On Windows x64 place the matching ANGLE DLLs beside the release executable. Supply the current decimal DXGI LUID for each run. LUIDs can change on reboot. Use Chrome with hardware acceleration, Playwright and Pillow. Capture stdout in UTF-8. The argument-free executable and browser script exercise the original hybrid scene with a dashed outline. For the native comparison all four paths use the same scene without that outline. Use a separate browser invocation with `--transparent` for alpha checks.

The first 12 frames compare every RGB pixel with the local software renderer. Only the following 40 frames contribute to timing. Each frame changes child opacity. GPU submission excludes the explicit diagnostic `finish` call. The inclusive column measures elapsed host time through that call, not device timestamps or display latency. Browser command buffering and timer precision limit cross-platform comparisons. GPU snapshots involve device-local copies even with zero host pixel uploads and readbacks.

```powershell
python -B tools/verify.py L3
cargo build --locked -p ruvis --release --features desktop,gles --example effect_matrix
& "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $intelLuid > intel.log
& "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $nvidiaLuid > nvidia.log
cargo build --locked -p ruvis --release --target wasm32-unknown-unknown --features webgl2 --example effect_matrix
python -B tools/effect_matrix.py $chrome --native > web.log
python -B tools/effect_matrix.py $chrome --transparent
python -B tools/effect_report.py intel.log nvidia.log web.log
```

## Windows x64 Release measurements

Chrome 159.0.8154.108 used Intel ANGLE D3D11. Each entry is median / P90 in ms for the 192×128 scene with a conic field, inset shadow, backdrop blur, foreground Gaussian and drop shadow. All three GPU paths matched their software reference on 12/12 validation frames, with zero pixel uploads and zero timed readbacks. The browser finish result is host-side only. Do not rank GPU speeds from it. Cold shader compilation and first-frame readback are excluded. Both adapters passed the filtered D3D11 texture comparison and the hard-edge mask with channel swap. Transparent WebGL2 checked premultiplied color and canvas alpha separately.

| Backend | Paired software | Submit | Through finish |
| --- | ---: | ---: | ---: |
| Intel UHD · ANGLE D3D11 | 14.250 / 18.127 | 0.171 / 0.264 | 2.496 / 2.751 |
| NVIDIA RTX 3060 Laptop · ANGLE D3D11 | 13.871 / 14.219 | 0.109 / 0.142 | 0.461 / 0.530 |
| WebGL2 · Intel UHD | 13.5 / 13.7 | 0.1 / 0.1 | 0.1 / 0.2 |

First native use in this run, including shader initialization and validation readback, took 5.341 s on Intel and 5.181 s on NVIDIA. This can stall an interactive frame. Measure cold and warm starts separately before enabling effects in a latency-sensitive window.

[Startup and recovery](gpu-start.md)
