# Windows GLES and ANGLE D3D11

[Documentation](README.md) · [简体中文](gles.zh-CN.md)

## Enable a window

Build with `cargo build --locked -p ruvis --features gles --example gles`. Use a trusted, architecture-matched [ANGLE](https://github.com/google/angle) build with D3D11 and GLES 3. Place its matching `libEGL.dll` and `libGLESv2.dll` beside the executable. Provide the runtime dependencies required by that build. Keep its license and third-party notices when redistributing. The crates do not bundle ANGLE. Only install application-controlled binaries in this directory.

```rust
#[cfg(all(feature = "gles", windows))]
fn configure(scene: &mut ruvis::ui::Scene, adapter: Option<u64>) {
    scene.set_angle_adapter(adapter);
    scene.prefer_angle(true);
}
```

The snippet assumes the application forwards a feature named `gles` to `ruvis/gles`. The Cargo feature enables desktop support. Selection is per scene and defaults to software. The adapter accepts a current DXGI LUID packed as high and low 32-bit halves. Use `None` for ANGLE's default. Re-enumerate after reboot. A selected LUID requires [EGL_ANGLE_platform_angle_d3d_luid](https://github.com/google/angle/blob/main/include/EGL/eglext_angle.h). Check `Stats::gpu_renderer` and `gpu_fallback` after presentation. Linux and macOS have experimental Vulkan and Metal paths respectively. The geometry core has no dependency on the driver.

## Frame and resource ownership

The UI thread prepares layout and damage and borrows commands for synchronous submission. Native graphics calls live in the desktop driver module of `ruvis-gles`. Each window owns a context, an atlas and reusable snapshot textures. The event thread shares displays by adapter. A resize recreates the window surface. Suspension releases the resources.

### Preservation and submission

When EGL advertises [EGL_NV_post_sub_buffer](https://registry.khronos.org/EGL/extensions/NV/EGL_NV_post_sub_buffer.txt), the host requests the extension at surface creation and checks the resulting surface. A supported surface retains its color buffer. The renderer clears and replays disjoint damage directly into that buffer and posts their bounding rectangle once, converting top-left coordinates to EGL's bottom-left origin. Even a full post uses the same operation to preserve subsequent partial draws. An exposure without damage posts the full retained image. The swap interval is unchanged.

Other surfaces retain a private RGBA8 framebuffer and blit it to the default target before swapping. This fallback costs about 31.6 MiB for a 4K color attachment. A partial post avoids the application-side full blit. The driver and compositor may still copy pixels or wait for earlier work. Inspect `Stats::gpu_partial` for the active path.

### Fills and groups

An opaque undecorated root supplies the damage clear color. Rectangular fills of at least 131,072 physical pixels without stroke or radius use a short shader. The vertex stage projects each corner onto the gradient axis. The fragment stage clamps the interpolated factor before mixing premultiplied colors. Other primitives share the general shader. Batches flush on pipeline changes, snapshots, atlas rewind or 4,096 instances.

For a plain rectangular panel with group opacity, compute the union bounds of visible descendants and shadows inside the damaged panel. Draw up to four disjoint outer strips with direct opacity using the original gradient coordinates. Only the inner rectangle needs a saved background. Draw the inner fill and children before mixing the background back once. A childless panel blends directly. Rounded clips, focus rings, scrollbars and decoration keep the general snapshot path. Nested groups use one scratch texture per active depth with a combined limit of 32 million pixels per context.

### Atlas growth

A solid-only scene uses a one-pixel placeholder. The first glyph or raster starts a square RGBA8 atlas with a minimum side of 512 pixels (1 MiB). When the shelf allocator fills up, the renderer flushes queued users, drops old placements and doubles the side up to 2,048 (16 MiB). The atlas rewinds at the limit. Glyph keys include font, size, subpixel position and ink. Images and editors use retained handles and upload after rerasterization. `Stats::gpu_atlas_bytes` reports the current pixel payload. The software cache budget excludes GPU storage, presentation buffers and driver allocations.

## Limits and recovery

- The Windows path uses an opaque canvas. Unsupported affine transforms select software for ordinary scenes. Shared D3D11 textures require the hardware path. Removing the transform allows the next eligible frame to return to GLES.
- An atlas entry cannot exceed 2,048 pixels in either dimension. Excessive scratch demand, resource allocation failure or submission errors can trigger a retry and software fallback. A failed initialization or repeated failure keeps software active. To retry, present one frame with the preference disabled, then enable it again.
- Inspect `Stats::gpu_batches`, `gpu_uploads` and `composition_bytes`. The latter measures active snapshot payload. `Scene::render()` remains the software entry point. Normal GPU frames do not update `pixels()` or PNG output. Enable `set_angle_readback(true)` for synchronous diagnostics only.
- Video memory usage, device unplug, driver reset during presentation and multi-monitor migration require hardware-specific validation. Submission time excludes subsequent scanout and can include driver waits.

## Reproduce

On Windows run the built example with `--verify`, optionally adding `--luid=<decimal>`. It compares CPU and GPU RGB values and forces a transformed frame followed by recovery. Run a separate copy without the runtime DLLs with `--expect-software`. Run `cargo test --workspace --all-features --locked` for headless regressions. For fault injection, locate the unit-test binary printed by `cargo test -p ruvis --lib --features gles --locked --no-run`. Place it beside the two DLLs and run it with `--ignored swap_failure_replays_then_falls_back`. This also exercises two contexts on the same display, window retirement and glyph reuse. The injected error occurs immediately before swap and does not simulate a physical device removal.

## Offscreen ANGLE rendering

On Windows with the `gles` feature, `scene.render_angle() -> Result<Stats, String>` creates a surfaceless D3D11 context, renders a complete frame and synchronously reads it into `scene.pixels()`. Check `Stats::gpu_renderer` for the actual adapter. The executable needs the ANGLE DLL pair alongside it. Use the same event thread for active windows and captures. An unavailable device, a concurrent owner on another thread or an unsupported scene returns an error. This diagnostic call leaves the next frame fully invalidated. `scene.render()` continues to use software.

Square-cornered panels with four opaque, positive integer border widths and a nonempty interior use a GLES triangle mesh for independent side colors. Horizontal bands are painted first. The vertical sides interpolate signed distances from each trapezoid's centroid to its edges, with an outer strip for fractional coverage. Rounded, translucent or degenerate joins retain the analytic distance path. Retained framebuffers use top-down logical rows, with a vertical flip at presentation. Direct window surfaces keep their native orientation.

[Platform backends and runtime checks](platforms.md) · [Shared textures and synchronization](textures.md)
