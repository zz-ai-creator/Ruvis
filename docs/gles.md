# M10 P2 · Windows GLES backend

[简体中文](gles.zh-CN.md) · [M10](m10.md)

## Enable a window

Build with `cargo build --locked -p ruvis --features gles --example gles`. Use a trusted, architecture-matched [ANGLE](https://github.com/google/angle) build with D3D11 and GLES 3. Place its matching `libEGL.dll` and `libGLESv2.dll` beside the executable. Provide the runtime dependencies required by that build. Keep its license and third-party notices when redistributing. The crates do not bundle ANGLE. Only install application-controlled binaries in this directory.

```rust
#[cfg(all(feature = "gles", windows))]
fn configure(scene: &mut ruvis::ui::Scene, adapter: Option<u64>) {
    scene.set_angle_adapter(adapter);
    scene.prefer_angle(true);
}
```

The snippet assumes the application forwards a feature named `gles` to `ruvis/gles`. The Cargo feature enables desktop support. Selection is per scene and defaults to software. The adapter accepts a current DXGI LUID packed as high and low 32-bit halves. Use `None` for ANGLE's default. Re-enumerate after reboot. A selected LUID requires [EGL_ANGLE_platform_angle_d3d_luid](https://github.com/google/angle/blob/main/include/EGL/eglext_angle.h). Check `Stats::gpu_renderer` and `gpu_fallback` after presentation. On other operating systems the desktop path stays on software. The geometry core has no dependency on the driver.

## Delivery and acceptance

| ID | Implementation | Verification |
|---|---|---|
| P2-1 | Request an [ANGLE D3D11 display](https://chromium.googlesource.com/angle/angle/+/main/extensions/EGL_ANGLE_platform_angle_d3d.txt), ES 3 context and HWND surface. | Check the renderer string on each adapter, swap and resize the client. |
| P2-2 | Consume ordered Draw handles and physical damage through the existing Backend interface. | Replay changed regions against a retained RGBA8 canvas. |
| P2-3 | Instance rectangle fills, independent corner radii, inset stroke and two-stop linear gradients. | Compare readback with the software scene, including partial opacity. |
| P2-4 | Shape with the existing font system. Upload colored glyphs, decoded images, SVG rasters and editor layers into a shared atlas. | Check atlas boundaries, uploads and reuse. |
| P2-5 | Intersect clips, shade outer shadows and save the background for nested opacity and rounded clips. | Exercise overlapping children and a rounded, translucent parent. |
| P2-6 | Batch adjacent instances and retain textures across frames. | Check draw counts, atlas rewind and motion without rerasterizing glyphs. |
| P2-7 | Recreate a failed context once, invalidate the full canvas and retry. Keep a software surface available. | Check missing runtime, software fallback, recovery and a fresh full repaint. |
| P2-8 | Compare identical input schedules with software and GPU renderers. | Measure the nine workloads below, then mixed interaction and one/two overlays at 1080p and 4K. |

## Frame and resource ownership

The UI thread prepares layout and damage once and borrows commands for submission. The Windows driver crate isolates native calls. The main crate continues to forbid unsafe code. Each window owns a context, an offscreen framebuffer, an atlas and reusable snapshot textures. Displays are shared by adapter on one event thread. Surface size changes recreate the EGL surface. Suspension releases window resources.

The renderer clears only dirty rectangles. Each instance carries clip and local bounds, premultiplied colors, gradient endpoints, radii, border, opacity and texture coordinates. A batch ends at a snapshot, texture change, atlas rewind or 4,096 instances. The 2,048 × 2,048 RGBA8 atlas costs 16 MiB per active context. It packs rows and flushes pending work before reusing storage. Glyph keys include subpixel position, font, size and ink. Raster images and editors use retained handles and are uploaded again after rerasterization.

For group opacity, copy the clipped backdrop, render descendants in order, then mix the saved backdrop over the result using the inverse group coverage. This applies opacity once to the combined result. A simple leaf can blend directly. A complete canvas blit precedes each swap because a new back buffer may have undefined contents. A 4K canvas alone costs about 31.6 MiB. Driver allocations, snapshot textures, the CPU surface and the swap chain are additional. The backdrop texture pool is limited to 32 million pixels per context. The software render cache budget does not limit GPU allocations.

## Limits and recovery

- The Windows path uses an opaque canvas. Nonidentity affine transforms currently select software for the scene. Removing the transform allows the next eligible frame to return to GLES.
- An atlas entry cannot exceed 2,048 pixels in either dimension. Excessive scratch demand, resource allocation failure or submission errors can trigger a retry and software fallback. A failed initialization or repeated failure keeps software active. To retry, present one frame with the preference disabled, then enable it again.
- Inspect `Stats::gpu_batches`, `gpu_uploads` and `composition_bytes`. The latter measures active snapshot payload. `Scene::render()` remains the software entry point. Normal GPU frames do not update `pixels()` or PNG output. Enable `set_angle_readback(true)` for synchronous diagnostics only.
- Video memory usage, device unplug, driver reset during presentation and multi-monitor migration require hardware-specific validation. Submission time excludes subsequent scanout and can include driver waits.

## Reproduce

On Windows run the built example with `--verify`, optionally adding `--luid=<decimal>`. It compares CPU and GPU RGB values and forces a transformed frame followed by recovery. Run a separate copy without the runtime DLLs with `--expect-software`. Run `cargo test --workspace --all-features --locked` for headless regressions. For fault injection, locate the unit-test binary printed by `cargo test -p ruvis --lib --features gles --locked --no-run`. Place it beside the two DLLs and run it with `--ignored swap_failure_replays_then_falls_back`. This also exercises two contexts on the same display, window retirement and glyph reuse. The injected error occurs immediately before swap and does not simulate a physical device removal.

Use a 1,200 × 800 physical window at 125% scaling, a 10,000-record model, 16 pooled rows, eight gradient cards with 12 bars each, a field, a progress bar and two menus. Exercise scroll, field mutation, menu visibility, chart motion, background changes, combined interaction, alternating 1,100 × 750 and 1,200 × 800 sizes, and one then two translucent overlays. At 1,920 × 1,080 and 3,840 × 2,160 extend the overlays with the client, preserving their margins. Keep display scale, pacing, build profile and input order fixed. Use 12 warmups and 60 timed updates per round, three rounds per path. Report median round P50/P95 and counts over budget. Verify adapter identity and collect screenshots separately from timing. A 60 Hz input schedule does not establish sustainable high-refresh throughput.
