# Images and resource loading

[Documentation](README.md) · [简体中文](images.zh-CN.md)

`Image::decode` accepts PNG, UTF-8 SVG, JPEG and static WebP. It does no file or network lookup. The host supplies bytes and schedules work. Images and caches implement Send and Sync. Share a cache on workers with `Arc<Mutex<ImageCache>>`. The key must identify immutable content. The LRU budget covers decoded bitmap pixels. Live SVG trees are shared through weak references. At most 1,024 entries are retained and keys over 4,096 bytes bypass caching. The budget excludes active images, decoding scratch space and renderer layers.

`Visual::Picture` measures in logical pixels. One definite content dimension sets the other proportionally. Two definite dimensions define the box. The image fits inside padding and border. Stretch, Contain, Cover, Natural and ScaleDown correspond to fill, contain, cover, none and scale-down. Position uses fractions of remaining space, including negative space when cropped. The default is [0.5, 0.5]. Natural dimensions follow display scale.

Apply `set_image_background`, layout border widths and `set_decoration` to the same node. Use `set_clip_radius` for a fixed radius or `set_clip_radius_ratio` for a fraction of the shorter side. A ratio of 0.5 makes a square circular. Opacity applies to the group. `set_image_alt` exposes Role::Image outside the tab order. Blank or absent text removes that role. Software and GLES share the raster layer.

## Replacing a resource

Decode away from the event loop. Before applying the result, compare the request identity with the resource still bound to the node. A handle can remain valid while its URL or bytes have changed. Test late completion by completing two requests in reverse order.

[Layout, sizing and overflow](layout.md) · [External windows and bitmap surfaces](surfaces.md)
