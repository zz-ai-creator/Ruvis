# Native GPU effects and composition

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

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

Check `Stats::gpu_effect_passes`, `gpu_effect_fallback_pixels`, `gpu_fallback` and transfer counters together. Transformed groups and blends beyond SourceOver and Screen may still require software replay on opaque targets. Unsafe replay on transparent or external targets and exhausted budgets can return errors. Text and images may still use atlases. Fixture parity does not imply pixel identity across arbitrary CSS effects.

## P8 advanced effects and visual acceptance

### Architecture and implementation order

Freeze P8-8 controls first. Verify fields, shadows and filters before combining masks, outlines, text and groups. Scene owns nodes, order and damage. Software composites premultiplied pixels. Both GPU hosts share instances, the effects shader and blend operations. Drivers manage intermediate textures. Deploy the WebGL host, WASM and shaders together.

| Area | Implementation and validation |
| --- | --- |
| P8-1 gradients | Use half-open stop intervals. Skip empty interior intervals while preserving endpoint extension. Test coincident stops, repetition, physical aspect ratio and fractional alpha. |
| P8-2 shadows | Bilinearly sample source alpha at physical offsets with transparent exterior before blur. Inset spread uses the inner edge. Check signed half pixels, removal and layer order. |
| P8-3 filters | Preserve declaration order. Evaluate component transfer in straight byte space before premultiplication. Invert then remove green to distinguish reversed order. Test blur and backdrop separately. |
| P8-4 masks | `Scene::set_mask_stack(h, &[(MaskComposite, PreciseFill)])` accepts up to 16 fields bottom first. Seed with the first alpha. Empty clears and invalid leaves prior state intact. Multiply by existing masks. |
| P8-5 outlines | Accumulate arc length along the rounded centerline for direct GPU dots and dashes. Software retains stroked paths. Antialiasing at joins and seams may differ. |
| P8-6 text | Reuse one scratch mask across text shadows. GPU caches the raster in the atlas. Check that opacity changes avoid reupload. Transparent editor LCD remains software only. |
| P8-7 compositing | Clip the subtree before backgrounds, filters and masks. Blend before group opacity. Untransformed effects support rounded clips, radial masks and Screen. Test rotated groups for tile replay and pixel fidelity. |
| P8-8 integration | `tools/effect_matrix.py --native` compares independent cases for four masks, hard stops, inset shadow and ordered filters. Separate validation from timing. Retain startup, steady-state and context recovery gates. |

Let s denote incoming alpha and d accumulated alpha. Add, Subtract, Intersect and Exclude compute `s+d*(1-s)`, `s*(1-d)`, `s*d` and `s*(1-d)+d*(1-s)`. Reverse CSS lists with each operator attached to its layer. The GPU saves the source, clears the workspace, accumulates masks and restores the source using destination alpha. Intermediate RGBA8 rounding may differ from floating-point software accumulation.

## Reproduction

On Windows x64 place the matching ANGLE DLLs beside the release executable. Supply the current decimal DXGI LUID for each run. LUIDs can change on reboot. Use Chrome with hardware acceleration, Playwright and Pillow. Capture stdout in UTF-8. The argument-free executable and browser script exercise the original hybrid scene with a dashed outline. For the native comparison all four paths use the same scene without that outline. Use a separate browser invocation with `--transparent` for alpha checks.

The first 12 frames compare every RGB pixel with the local software renderer. Only the following 40 frames contribute to timing. Each frame changes child opacity. GPU submission excludes the explicit diagnostic `finish` call. The inclusive column measures elapsed host time through that call, not device timestamps or display latency. Browser command buffering and timer precision limit cross-platform comparisons. GPU snapshots involve device-local copies even with zero host pixel uploads and readbacks.

Browser tools now build matched Skia modules on demand. Follow the [browser setup](web-settings.md) to activate Emscripten. Previous WebGL2 measurements describe the earlier implementation.

```powershell
python -B tools/verify.py L3
cargo build --locked -p ruvis --release --features desktop,gles --example effect_matrix
& "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $intelLuid > intel.log
& "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $nvidiaLuid > nvidia.log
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

## P8 measurements

Windows x64 Release with Chrome 159.0.8154.108 using Intel ANGLE D3D11. The 12 validation and 40 timing frames follow the protocol above. Values are median / P90 in ms. Desktop rows use the disk-cache run. Software is paired with the GPU in each row. WebGL2 completion measures host calls only.

| Backend | Software | GPU submission | Including finish |
| --- | ---: | ---: | ---: |
| Intel UHD | 13.789 / 14.844 | 0.141 / 0.192 | 1.500 / 1.799 |
| RTX 3060 Laptop | 13.885 / 14.022 | 0.108 / 0.253 | 0.456 / 0.747 |
| WebGL2 | 13.55 / 15.00 | 0.10 / 0.20 | 0.10 / 0.20 |

Run `tools/gpu_start.py` with both LUIDs, `--chrome`, `--startup-targets` and the P7 `--baseline`. Steady state passed and startup failed. First draws took 364.34 and 273.40 ms against 200 ms. Disk-cache device initialization took 36.32 and 246.03 ms against 30 ms. First draw timing starts after device creation. Runs isolate program caches and leave driver caches intact. Patterned outlines and fractional shadow sampling link a detail program on first use. The standard performance fixture excludes this cost.

Each hardware path matched software RGB for 12 frames with no pixel uploads or timed validation readbacks. Three Chrome blur regions and four mask combinations matched exactly. Separate `effects2` and `text_effects` tests check stroke gaps, half-pixel shadows, rotated replay and text texture reuse. These checks do not establish arbitrary outline, font or gradient parity with Chrome at every scale.

A separate comparison alternated P7 `2231965` and the candidate in the order P7, P8, P8, P7, P7, P8. Both desktop executables had the same name and ANGLE DLLs with a private program cache per run. Values in ms are medians of three run medians, with a separate median of three first draws. Software timings varied. Steady GPU differences were small. Both adapters regressed on cold first draw and need investigation. The original gate above remains authoritative.

| Path | P7 → P8 software | P7 → P8 including finish | P7 → P8 cold first draw |
| --- | ---: | ---: | ---: |
| Intel UHD | 13.644 → 14.362 | 1.730 → 1.733 | 189.47 → 253.37 |
| RTX 3060 Laptop | 13.931 → 14.262 | 0.446 → 0.445 | 184.36 → 216.09 |
| WebGL2 | 13.2 → 14.8 | 0.1 → 0.1 | Unmeasured |

## Cold draw follow-up

ANGLE traces localized the regression to compiling and linking the effects program on first use. Group masks and inset shadows share corner distances, single-tap operations share texture addressing, and RGBA quantization uses equivalent vector operations. Pixel and timing assertions are unchanged.

Cells show median effects link / first draw through finish in milliseconds. The draw includes linking and excludes device initialization. Rotate three builds across three processes per adapter per build with fresh program caches. Driver caches were retained.

| GPU | P7 (2231965) | P8 (6739e1d) | P8 optimized |
| --- | ---: | ---: | ---: |
| Intel UHD | 174.10 / 197.66 | 181.65 / 204.15 | 168.14 / 193.05 |
| RTX 3060 Laptop | 164.37 / 185.84 | 189.92 / 212.17 | 153.25 / 174.24 |

```sh
python -B tools/gpu_compare.py p7/effect_matrix.exe p8/effect_matrix.exe optimized/effect_matrix.exe --adapters 92382 102017
```

Use matching Release executable names, identical ANGLE libraries and local adapter IDs. Run the original gpu_start.py gate separately. An earlier rotation included a 381.51 ms optimized Intel draw, so individual runs can exceed 200 ms.

Both full gates failed. In Intel / NVIDIA order, cold draws took 183.42 / 173.40 and 175.63 / 192.78 ms, below 200 ms. Disk-hit initialization took 45.60 / 249.75 and 41.75 / 266.95 ms, above 30 ms as on P7. Steady medians through finish were 1.8558 / 0.7367 and 1.8165 / 0.4933 ms. Only NVIDIA on the second run met P7 p90 (1.8114 / 0.6971 ms). Median WebGL2 submission was 0.1 ms both times. All timings are host measurements.
