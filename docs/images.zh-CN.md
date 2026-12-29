# 图像与资源加载

常规 `ui`、`desktop` 和 `skia-gpu` 内置 PNG、JPEG、SVG 和 WebP。`media` 增加 GIF、APNG、动画 WebP 和静态 AVIF。`window` 与 `vulkan` 可用于不含上述图像格式的精简窗口。

[文档导航](README.zh-CN.md) · [English](images.md)

## 按需选择动画解码器

启用 `animation` 即可用 Skia 解码 GIF 和动画 WebP，同时启用 `ui-core` 与 `webp`。`Image::decode` 可读取这两类图像的首个显示帧。播放时先调用 `ui::media::Animation::decode(bytes, budget)`，再用 `sample(elapsed)` 取帧。预算按保留的 RGBA 显示帧计算，单帧最多 3,200 万像素，总计不超过 4,096 帧和 512 MiB。

| Cargo 特性 | `Animation::decode` 增加的格式 | 依赖 |
| --- | --- | --- |
| `apng` | APNG | 启用 `animation`、`png` 和 `image` 的 PNG 解码器 |
| `avif` | 静态 AVIF | 启用 `animation` 和 `avif-rust` |
| `media` | 以上两种 | 启用 `ui`、`apng` 和 `avif` |

只需全部动画解码器和静态 AVIF 时，可组合 `apng,avif`，无需完整 `ui` 预设。`Animation::decode` 遇到未启用的格式返回 `Error::Image`。静态 PNG 通过 `Image::png` 读取，静态 AVIF 通过 `Animation::decode` 读取并返回一帧。在 `ui::CAPABILITIES` 中按特性同名条目查询，修订均为 1。

[已验证的 Skia 构建](skia-dependency-results.zh-CN.md)只能识别[双帧 APNG 样本](../crates/ruvis/tests/media.rs)中的一帧。锁定的 Rust 绑定没有 AVIF 解码入口。待 Skia 通过对应格式的显示帧、时序与预算测试后，再评估移除各自依赖。Linux 和 macOS 的剪贴板图像等其他特性也可能独立引入 `image`。

## 加载静态图像

`Image::decode` 支持 PNG、UTF-8 SVG、JPEG 和静态 WebP。宿主提供字节并调度解码，解码器不读取外部文件或网络资源。图像和缓存均实现 Send 与 Sync，工作线程可通过 `Arc<Mutex<ImageCache>>` 共享缓存。键必须标识不可变的内容版本。LRU 预算覆盖解码后的位图像素，通过弱引用共享仍在使用的 Skia SVG 录制对象。最多保留 1,024 个条目，超过 4,096 字节的键不进缓存。预算不包含使用中的图像、解码临时内存及渲染图层。

`Visual::Picture` 按逻辑像素测量。只确定一个内容尺寸时等比推导另一轴，同时指定两轴时按给定尺寸布局。图像适配范围为扣除边框和内边距后的内容区。Stretch、Contain、Cover、Natural、ScaleDown 分别对应 fill、contain、cover、none、scale-down。定位按剩余空间比例计算，裁剪时剩余空间可为负值，默认居中 [0.5, 0.5]。自然尺寸跟随显示缩放。

同一节点可通过 `set_image_background`、布局边框宽度及 `set_decoration` 设置背景和边框。使用 `set_clip_radius` 指定固定半径，或通过 `set_clip_radius_ratio` 指定相对短边的比例。正方形设为 0.5 时呈圆形。透明度应用到整组。`set_image_alt` 提供不参与 Tab 顺序的 Role::Image，空白或缺省文本会移除图像角色。Skia 在 CPU 与 Vulkan 表面绘制图像。

## 替换资源

在事件循环外解码。在应用结果前，将请求标识和节点当前绑定的资源比较。即使句柄仍有效，资源地址或字节也可能已变化。可以让两个请求按相反顺序完成，检查较早的结果是否覆盖了新图像。

[布局、尺寸与溢出](layout.zh-CN.md) · [外部窗口与位图表面](surfaces.zh-CN.md)
