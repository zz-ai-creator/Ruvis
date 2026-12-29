# Skia scene backend

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

The opt-in Windows desktop feature `skia-renderer` advertises capability `skia-renderer` revision 1. It includes the selective raster features `skia-cpu` and `skia-glyphs`. Default geometry builds remain independent of Skia. The normal scene feature enables only the default CPU Skia build. It does not select GL, GLES, ANGLE, Direct3D or wgpu. Only the optional hardware probe selects Skia's D3D feature. Build it in a separate Cargo invocation so feature unification cannot enlarge the raster demos.

## Responsibilities

The application and Ruvue own composition and state. Ruvis owns scene lifetime, Taffy layout, picking, input, text shaping, order, clips, invalidation and synchronous dispatch. The internal `RenderBackend` receives the current command stream and damage. The Skia adapter records supported paint operations, manages bounded retention and uses Skia for rasterization. The legacy renderer remains necessary for existing platform and feature coverage. Switching the experimental feature on does not change the public scene model.

Supported paths include panels, unequal corner radii, solid borders, linear fills, exterior shadows, rounded child clips, backdrop blur, shaped labels, vector paths, raster images and bitmap surfaces. The compiler conservatively rejects groups requiring semantics it cannot preserve. Examples include arbitrary filters, transforms, group opacity, editing overlays, native controls, text decorations and masks. A CPU frame then enters the compatibility painter with `Stats::skia_fallback` set. Entering it after a retained frame forces full damage. Rejoining the Skia path rebuilds the baseline. Separate Drawing and Canvas2D raster pipelines are outside this feature.

## Frame correctness

A recorded command is reusable only when its visual inputs, physical bounds, effective clip, scale, typography, styling and resource identity match. A reverse sweep retains effects and prior paint that intersects their input bounds, including a conservative blur halo. Later independent items can replay in order above this plane. Changing the effect dependencies invalidates the plane. On a hit the compositor restores old and new damage, clips once to their union, and replays intersecting foreground operations. Plain lists restore from the clear color and skip the full-size plane. Complexity caps favor a conservative repaint for very large scenes. The counters `retained_draws`, `skia_draws`, `skia_blurs` and `skia_shadows` describe work in the current frame.

`Scene::set_render_cache_budget` defaults to 16 MiB. Zero records and paints the original order without retained commands. `render_cache_bytes` estimates retained pictures and their payloads plus backing pixels. Shared fonts, Skia allocator caches, transient layers, the application and operating system surfaces are outside this estimate. A changed base can still cost a full frame. This implementation targets repeated edits in a stable layout.

## Host surface

`Scene::render_skia_surface` paints a complete frame into a caller-owned Skia surface of matching physical dimensions. Use a fresh full clip and a top-left origin. The host supplies the context and controls flushing, queue completion, presentation and recovery. The call rejects mismatched dimensions, shared D3D11 texture input and unsupported paint commands. It invalidates the software baseline, including on a failed submit. A successful call with a raster target says nothing about hardware acceleration. The hardware probe requires a non-software D3D12 adapter, reads back RGBA8 premultiplied pixels, checks the dynamic bitmap and compares the RGB result to a new CPU frame.

The probe exercises a bitmap in GPU composition. Bitmap upload, shared texture interop, desktop swapchain presentation and device loss are distinct capabilities. Retain the existing GLES path for shared textures. Consult [the lab methodology](../tools/software-lab/README.md) before interpreting timing or package size.
