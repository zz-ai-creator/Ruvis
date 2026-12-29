# External windows and bitmap surfaces

[Documentation](README.md) · [简体中文](surfaces.zh-CN.md)

Choose a native child window when an external renderer must own its presentation surface. Choose a bitmap for scene clipping, stacking and opacity. A bitmap carries straight-alpha RGBA8 data.

## External presentation

Check `surface-layout` revision 1 for geometry with the `ui` feature. A Windows build with `desktop` also advertises `surface-hwnd` revision 1. Offscreen rendering never creates an operating system window or invokes presentation callbacks.

Use a leaf with a definite size or provide a finite positive natural size. The registration is moved to one node. A host can retain copies of the target on a rendering thread.

```rust
use ruvis::ui::{Error, Handle, ImageFit, Scene, Surface, SurfaceTarget};

fn bind(scene: &mut Scene, node: Handle,
        present: impl FnMut(Option<SurfaceTarget>) + Send + 'static) -> Result<(), Error> {
    scene.set_surface_intrinsic(node, Some([640., 360.]))?;
    scene.set_image_fit(node, ImageFit::Contain)?;
    scene.set_image_position(node, [0.5, 0.5])?;
    scene.set_surface(node, Some(Surface::new(present)))
}
```

On the first visible desktop frame the UI thread creates a child of the actual host. A dedicated worker calls the registration with `Some(target)`. Return after starting the presenter. Read `target.layout()` on subsequent frames, including after scrolling, resizing, or changing display scale. Hiding the element preserves its identity. The child is disabled for pointer interaction so the scene can own input.

On replacement, explicit detachment with `set_surface(node, None)`, node removal, or ordinary host close, the child is hidden and the target becomes inactive. The same worker receives `None`. Stop presenting and release all resources using the window before this call returns. The host keeps processing messages during release. A callback that never returns prevents normal teardown. Never destroy or reparent the borrowed child. Retaining a target does not keep the window alive. Clear intrinsic size separately when a detached node should lose its natural dimensions.

All rectangles use left, top, width and height. The logical content box excludes padding, borders and reserved scrollbars. The fitted box includes cropped pixels. The clip intersects the fitted box, content and ancestor clips. `pixels()` gives physical host coordinates for the whole destination. `local_clip()` gives the child-local physical clip. Convert client input from physical to logical units with `scale` before calling `host_to_source`. Both conversion directions return `None` outside the visible area. The fit options are Stretch, Contain, Cover, Natural and ScaleDown. Position fractions apply to the remaining space even when it is negative.

The child occupies a separate native plane. Use rectangular, opaque, untransformed hosts. Fractional opacity or transforms hide the child. Rounded masks, scene overlays above the child, and capture of external pixels in scene screenshots are outside this contract.

Run `cargo test -p ruvis --features ui --test surfaces` for geometry and `cargo test -p ruvis-surface-win` on Windows for HWND ownership and clipping. On an interactive Windows desktop, run `cargo test -p ruvis --features desktop --lib window_mount_resize_visibility_and_release -- --ignored` for mount, resize, replacement and teardown.

## Composited bitmap surfaces

Create a shared frame on a worker with `SurfaceBitmap::rgba8(width, height, bytes)` (owned buffer) or `SurfaceBitmap::from_rgba8(width, height, &bytes)` (copy). The input is tightly packed straight RGBA8, top row first, up to 32 million pixels. Clones share the premultiplied data. Keep one pending frame per producer, call `Wake::request_redraw()` when the slot changes from empty to occupied, and take it in the frame callback before rendering. Offline callers can install a frame directly and render without a window.

Use `scene.set_surface_bitmap(node, Some(frame))` on an empty or panel node. The frame replaces a window binding and participates in scene clipping, opacity and stacking. Use `set_clip_radius` or `set_clip_radius_ratio` for rounded clipping. A new window binding clears the frame. Passing `None` to the bitmap setter restores the underlying visual. Explicit intrinsic dimensions override the frame size for layout, fitting and source coordinates. Clear that override separately to resume frame sizing. Same-size updates invalidate paint without remeasuring.

Read `surface_layout` and `surface_diagnostics` after layout. Transformed rectangles are host-space bounding boxes. Keep the layout snapshot intact for inverse mapping. Coordinate conversion tests rectangular clips and the local fitted and content boxes, without testing individual alpha samples or rounded masks. Visibility precedes occlusion. Overlap is a potential intersection. Occlusion requires a single later opaque rectangular panel covering the whole visible region. These hints cannot establish visibility through unrelated operating system windows.

Run `cargo test -p ruvis --features ui --test surface_bitmap` for the software path. On Windows with a Vulkan 1.1 hardware driver, run `cargo test -p ruvis --features skia-gpu --test surface_bitmap -- --ignored --test-threads=1` for [Skia GPU](skia-gpu.md) validation. Run `cargo test -p ruvis --features desktop --lib bitmap_worker_redraw -- --ignored` on an interactive Windows desktop.

[Texture slot ownership protocol](textures.md) · [Images and resource loading](images.md)
