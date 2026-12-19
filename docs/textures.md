# Shared textures and synchronization

[Documentation](README.md) · [简体中文](textures.zh-CN.md)

## Texture consumer protocol v1

The optional `texture` feature exposes `ruvis::texture` without enabling UI, GLES or a platform importer. The caller registers resources and validates producer sequence numbers before handoff. Create one `Consumer` per source generation on the rendering thread. Each of three slots can hold one accepted lease. Rejected leases remain the caller's responsibility.

Pass `copy = true` only for the newest visible frame. A newer accepted sequence demotes earlier pending copies, even when the newer frame is hidden. Recycle displaced work with `copy = false`. Call `supersede` when visibility changes without a new submission. Each `poll` tries each outstanding slot once without waiting. Schedule a later poll when it returns true. The attempt limit includes the first try. A host enforcing a wall-clock deadline should close the generation on expiry.

A successful acquire requires a release, even when skipping or when copying fails. `Copied` means the private copy was submitted and the shared slot was released. `Superseded` means release without copying. Both require the producer to acquire ownership again before writing. `Retired` forbids reuse in this generation. Call `close` on teardown or device loss to account for every remaining lease before discarding the consumer. Device loss must also invalidate backend resources. A new registration requires a fresh generation.

Run `cargo test -p ruvis --no-default-features --features texture --test texture` for mock synchronization and accounting.

## Windows D3D11 texture presentation

Enable `texture-d3d11` explicitly. This enables the consumer protocol and GLES. Selecting GLES alone does not enable texture imports. On Windows, select ANGLE with `Scene::prefer_angle(true)` and optionally specify the adapter LUID with `set_angle_adapter`. Use an empty leaf for transformed content. A bound texture requires hardware. Software rendering returns an error. Diagnostic `render_angle` creates a new context on every call and reads back pixels.

Attach `TextureSurface::new(callback)` with `Scene::set_surface_texture`. On every render request, including undamaged frames, the callback receives a temporary `TextureContext`. Do not block or switch graphics contexts inside it. Use the following lifecycle.

1. On a new `generation()`, retire previous leases and register fresh resources. `device()` is the actual hardware LUID. `register(slot, owned_handle, size)` consumes a duplicated NT handle. A generation accepts three slots of the same size up to 256 MiB combined. Each texture is limited to 16,384 per axis and 32 million pixels. Use default usage, one layer, one sample, one mip, RGBA8 UNORM, top-left origin, straight alpha, NT sharing and a keyed mutex. Registration supplies the natural dimensions unless overridden.
2. On the producer device acquire key zero, draw and release key one, publish a strictly increasing sequence and wake the window. `D3d11Producer` provides an optional CPU upload helper. Its `write` attempts immediate acquisition. Call `reclaim` only after rejection. Hardware producers can share their own render targets directly.
3. Call `accept(frame, copy)` on the rendering thread. Route rejected submissions back to the owner. Drain accepted work with `poll` and schedule another redraw if needed. Each slot has four attempts. Hidden frames still require recycling. A copied frame uses one GPU copy into private storage. Sampling and subsequent redraws no longer require producer ownership.
4. Unbind with `set_surface_texture(node, None)`. The host must retire outstanding receipts on callback drop or generation change. GPU objects are reclaimed on the next active driver pass or context teardown. Switching between window, bitmap and texture replaces the old binding.

The texture shader samples in the physical content box and premultiplies before bicubic filtering. Fractional scale may differ from CPU arithmetic by a channel level. Rotations use direct inverse sampling on the GPU, while the bitmap renderer filters an intermediate raster. Arbitrary transformed widget subtrees are unsupported. A shader copy is not a display timestamp.

The independent [Windows benchmark](../tools/texture-bench/README.md) compares a shared producer with a staging readback path. To run hardware checks, set `RUVIS_TEST_LUID` and `RUVIS_OTHER_LUID` to distinct decimal hardware LUIDs, supply the ANGLE libraries, and run `cargo test -p ruvis --features texture-d3d11 --test texture_d3d11 -- --ignored --nocapture --test-threads=1`. Swap the adapters and repeat. Inspect the printed differences separately from the behavior assertions.

[External windows and bitmap surfaces](surfaces.md) · [Windows GLES and ANGLE D3D11](gles.md)
