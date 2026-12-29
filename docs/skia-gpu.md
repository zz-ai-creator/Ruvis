# Skia desktop GPU

[Documentation](README.md) · [简体中文](skia-gpu.zh-CN.md)

Desktop scenes use the Skia CPU renderer by default. Enable `ruvis/skia-gpu` and call `scene.prefer_skia_gpu(true)` before opening the window. Skia Ganesh draws on Vulkan 1.1. The `ruvis-skia` platform crate uses ash and ash-window for device lifetime, window presentation and synchronization. No application-supplied graphics driver DLLs are needed.

```sh
cargo run --locked -p ruvis --features skia-gpu --example grid -- --skia-gpu
cargo run --locked -p ruvis --features skia-gpu --example skia_gpu -- --verify
```

The second example checks Windows readback. The Windows loader comes from the system directory. Linux requires the Vulkan loader, a graphics driver and the display extension for X11 or Wayland. macOS needs the Vulkan loader and MoltenVK. Window presentation requires a present-capable graphics queue, RGBA8 or BGRA8 UNORM and the sRGB nonlinear presentation space. Unsupported formats, separate presentation queues and unsupported alpha modes report errors. See the platform reports for actual test coverage.

## Integration and diagnostics

For external RGBA8 pixels, use a [bitmap surface](surfaces.md). The optional [`texture` protocol](textures.md) tracks leases independently of the renderer. Ruvis has no shared texture importer.

- Select a Windows adapter using `Scene::set_skia_gpu_adapter(Some(luid))` with a freshly enumerated DXGI LUID. Otherwise discrete hardware has priority. CPU devices are excluded by default. Enable `RUVIS_ALLOW_SOFTWARE_VULKAN=1` only for separately reported software diagnostics.
- Use `SkiaGpuRenderer::new(adapter)` for strict offscreen rendering. A desktop window can fall back to software. Check `Stats::gpu_renderer` and `gpu_fallback`. Set `RUVIS_DISABLE_VULKAN=1` in a test child to exercise initialization failure.
- On Windows, the event thread can retain a device across windows. Each window has its own Ganesh context. Background preparation transfers a device without a window or context. Use `RUVIS_SKIA_GPU_TRACE=1` for creation and reuse diagnostics, and check `gpu_display_reused`. On device failure, request `request_skia_gpu_reset()` and schedule a redraw.
- Each submission covers the swapchain image from a retained offscreen surface. Resize, present mode changes and expired images recreate the swapchain. Empty or minimized windows release it.
- Only requested readbacks update CPU pixels. One asynchronous request can be pending per renderer. It returns top-down RGBA8 at the size when queued. GPU timestamps span two graphics queue markers, including any starvation between them. At most four query pairs are in flight. Host `vk_present_time` includes image acquisition, drawing and queueing.
- The application texture atlas and program binary cache have been retired. Their legacy counters are zero and cannot quantify Ganesh memory, uploads or cache hits. Incremental Vulkan presentation is unavailable. The [browser host](web-settings.md) uses Skia CPU only.

## API changes

The desktop feature is `skia-gpu`. Use `SkiaGpuRenderer` for offscreen work and `vk_present_time` for host presentation time. Older ANGLE and browser GPU results apply only to their recorded revisions. See the [migration record](skia-migration.zh-CN.md).
