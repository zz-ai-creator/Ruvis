# Unsupported and unverified capabilities

[Documentation](README.md) · [简体中文](limitations.zh-CN.md)

This page describes the source tree. For a packaged build, check the enabled Cargo features and the [integration contract](integration.md). A native API can exist before a host maps it. Check the host's computed values and calls before attributing a difference to Ruvis.

## Platform limits

| Area | Current boundary | Application guidance |
| --- | --- | --- |
| Native Skia GPU | Vulkan 1.1 and a compatible driver are required. Window presentation also needs a present-capable graphics queue and an RGBA8 or BGRA8 UNORM swapchain. | Verify the [platform surface](platforms.md) and both probe modes. Test Linux X11 and Wayland separately. |
| Embedded windows and textures | Child windows require Windows. The `texture` protocol tracks ownership only. Ruvis cannot import shared textures. | Supply straight-alpha RGBA8 through a bitmap surface and account for CPU copies. |
| Browser | Only Skia CPU is available. | Use the [browser host](web-settings.md) with Canvas 2D. |
| File selection (CSS-48) | `Wake::pick_files` opens a Windows picker. Other platforms report failure. | Match results by request ID. Distinguish cancellation from failure and keep file authorization in the host. |
| File clipboard | `Transfer::Files` carries paths without a system cut or move intent. | Check platform errors. Keep the Linux clipboard instance alive. Never infer permission to delete a source from a copied path. |
| System environment (CSS-28, CSS-30) | Windows desktop supplies optional forced colors, palette, pointer precision and hover capabilities. Primary device information can be unknown. | Read `Scene::system_environment()` and subscribe with `on_system_environment`. Preserve unknown values. The last input event cannot establish device capabilities. |
| System cursors (CSS-22) | `Cursor` has no built-in wait, help or progress shape. | Custom cursor images are limited to 256 × 256 pixels. |

See [platform backends](platforms.md), [surfaces](surfaces.md), [texture protocol](textures.md) and [input devices](devices.md).

## Text, layout and accessibility

- [Typography and editor geometry](text-editor.md) Opt in to inline direction. Verify vertical writing, mixed levels and floats separately.
- Per-run axes depend on the selected face.
- CSS-22 · Use `set_selectable` on labels and `set_editor_selectable` on editors.
- AccessKit exposes visual rows. Verify partially clipped character geometry and screen readers independently.

See [inline layout](inline.md), [editing](editor.md) and [accessibility](accessibility.md).

## Rendering and performance

| Area | What remains open | How to check |
| --- | --- | --- |
| Gaussian blur (historical ANGLE) | A 320 × 224 isolated Intel ANGLE test at σ = 12 differed from software by 572 and 592 pixels on two frames. Both filter implementations showed the discrepancy. | Compare the same inputs and edge mode with software. Retain exact pixel assertions separately from timing. |
| Vulkan presentation | The retained GPU image is drawn into the entire acquired swapchain image. `gpu_partial` is false. Native readback synchronizes CPU and GPU when enabled. | Record `gpu_renderer`, `gpu_fallback`, `gpu_readback_bytes` and `vk_present_time`. Exclude diagnostic readback from normal presentation measurements. |
| GPU composition | Ganesh can merge or split logical effect steps. A supported operation on one backend can still differ on another. | Check `gpu_effect_passes`, `gpu_effect_fallback_pixels` and the actual pixels. Compare local and full redraw on the same backend. |
| Device startup (historical ANGLE) | The 30 ms disk-cache initialization gate remains unmet. Measured times were 46.35 ms on Intel and 249.76 ms on NVIDIA. NVIDIA steady P90 also rose from 0.426 to 0.473 ms in paired tests. | Record device initialization, first completed GPU draw and first visible frame separately. A provisional software frame does not satisfy the GPU gate. |

The [device measurements](device-runtime.md) and [GPU effects](gpu-effects.md) document the earlier ANGLE runs. [Skia Vulkan](skia-gpu.md) needs fresh startup, memory and pixel measurements. Passing a [Canvas2D](canvas.md) fixture does not certify [Drawing](drawing.md), a different driver or untested geometry.

## Host integration checks

Ruvis owns layout, font measurement, rendering and input. Hosts own CSS evaluation, HTML defaults, form validation and application actions. The identifiers below refer to Ruvis issues. These checks identify integration boundaries, not confirmed engine defects.

- **Layout and paint.** Compare computed inputs with the [native style APIs](style-api.md), [inline boxes](inline.md) and [layer effects](effects.md). For inline button groups, check wrapping and baselines locally even if the full-frame score passes. For a button in a list (CSS-34), compare with and without its label, then isolate native appearance, border and font metrics.
- **Controls.** Verify determinate fill, indeterminate animation and forced colors separately (CSS-36). For sliders (CSS-49), `Role::Slider`, `set_slider` and `on_slider_request` expose range semantics and accessibility requests. The host handles steps, keys, pointer capture and presentation.
- **Visual parity.** Keep the original stylesheet, markup and thresholds. Reduce differences to independent fixtures and compare native calls, local pixels and full frames. Report import, applied style and pixel agreement separately. See the [visual parity policy](architecture.md#visual-parity-with-chrome).

## Validation requiring a real environment

- Test native IME candidate placement during composition, scrolling and wrapping. Synthetic [browser input](web-settings.md) cannot verify a system candidate window.
- Check late UI Automation subscriptions, live monitor and DPI changes, device attachment and removal, and recovery after an actual driver reset.
- Record the adapter, driver, backend and scale. Separate software Vulkan, virtual Metal and browser Skia CPU results from desktop hardware evidence.
- Compare a [frame trace](profiling.md) with the presented client area. A clipped rectangle alone does not demonstrate accidental overflow. Verify the capture process's DPI context and distinguish offscreen output from a window screenshot.

See [verification levels](verification.md) for the local and hosted checks.
