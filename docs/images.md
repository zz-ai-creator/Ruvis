# Images and resource loading

The `ui`, `desktop` and `skia-gpu` presets include PNG, JPEG, SVG and WebP. The `media` preset adds GIF, APNG, animated WebP and still AVIF. Use `window` or `vulkan` for a small window configuration without these public codecs.

[Documentation](README.md) · [简体中文](images.zh-CN.md)

## Choose animation decoders

Enable `animation` for GIF and animated WebP using Skia. This includes `ui-core` and `webp`. `Image::decode` reads the first display frame of either format. For playback, call `ui::media::Animation::decode(bytes, budget)` and then `sample(elapsed)`. The budget covers retained RGBA frames. Each frame can contain up to 32 million pixels, with at most 4,096 frames and 512 MiB total.

| Cargo feature | Additional formats for `Animation::decode` | Dependencies |
| --- | --- | --- |
| `apng` | APNG | Enables `animation`, `png` and the PNG decoder in `image` |
| `avif` | Still AVIF | Enables `animation` and `avif-rust` |
| `media` | Both | Includes `ui`, `apng` and `avif` |

Enable `apng,avif` together for all animation decoders without the full `ui` preset. Disabled formats return `Error::Image` from `Animation::decode`. A still PNG uses `Image::png`. A still AVIF uses `Animation::decode` and yields one frame. Query the corresponding feature names in `ui::CAPABILITIES` at revision 1.

The [two-frame APNG sample](../crates/ruvis/tests/media.rs) yielded one frame with the [tested Skia build](skia-dependency-results.zh-CN.md). The pinned Rust bindings lack an AVIF decoder. Revisit each optional dependency once Skia passes the corresponding frame, timing and budget checks. Other features such as clipboard image support on Linux and macOS can independently enable `image`.

## Load still images

`Image::decode` accepts PNG, UTF-8 SVG, JPEG and static WebP. It does no file or network lookup. The host supplies bytes and schedules work. Images and caches implement Send and Sync. Share a cache on workers with `Arc<Mutex<ImageCache>>`. The key must identify immutable content. The LRU budget covers decoded bitmap pixels. Immutable Skia SVG pictures are shared through weak references. At most 1,024 entries are retained and keys over 4,096 bytes bypass caching. The budget excludes active images, decoding scratch space and renderer layers.

`Visual::Picture` measures in logical pixels. One definite content dimension sets the other proportionally. Two definite dimensions define the box. The image fits inside padding and border. Stretch, Contain, Cover, Natural and ScaleDown correspond to fill, contain, cover, none and scale-down. Position uses fractions of remaining space, including negative space when cropped. The default is [0.5, 0.5]. Natural dimensions follow display scale.

Apply `set_image_background`, layout border widths and `set_decoration` to the same node. Use `set_clip_radius` for a fixed radius or `set_clip_radius_ratio` for a fraction of the shorter side. A ratio of 0.5 makes a square circular. Opacity applies to the group. `set_image_alt` exposes Role::Image outside the tab order. Blank or absent text removes that role. Skia draws the image on CPU and Vulkan surfaces.

## Replacing a resource

Decode away from the event loop. Before applying the result, compare the request identity with the resource still bound to the node. A handle can remain valid while its URL or bytes have changed. Test late completion by completing two requests in reverse order.

[Layout, sizing and overflow](layout.md) · [External windows and bitmap surfaces](surfaces.md)
