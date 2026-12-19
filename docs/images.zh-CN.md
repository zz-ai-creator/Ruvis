# 图像与资源加载

[文档导航](README.zh-CN.md) · [English](images.md)

`Image::decode` 支持 PNG、UTF-8 SVG、JPEG 和静态 WebP。宿主提供字节并调度解码，解码器不读取外部文件或网络资源。图像和缓存均实现 Send 与 Sync，工作线程可通过 `Arc<Mutex<ImageCache>>` 共享缓存。键必须标识不可变的内容版本。LRU 预算覆盖解码后的位图像素，通过弱引用共享仍在使用的 SVG 树。最多保留 1,024 个条目，超过 4,096 字节的键不进缓存。预算不包含使用中的图像、解码临时内存及渲染图层。

`Visual::Picture` 按逻辑像素测量。只确定一个内容尺寸时等比推导另一轴，同时指定两轴时按给定尺寸布局。图像适配范围为扣除边框和内边距后的内容区。Stretch、Contain、Cover、Natural、ScaleDown 分别对应 fill、contain、cover、none、scale-down。定位按剩余空间比例计算，裁剪时剩余空间可为负值，默认居中 [0.5, 0.5]。自然尺寸跟随显示缩放。

同一节点可通过 `set_image_background`、布局边框宽度及 `set_decoration` 设置背景和边框。使用 `set_clip_radius` 指定固定半径，或通过 `set_clip_radius_ratio` 指定相对短边的比例。正方形设为 0.5 时呈圆形。透明度应用到整组。`set_image_alt` 提供不参与 Tab 顺序的 Role::Image，空白或缺省文本会移除图像角色。软件与 GLES 共用栅格图层。

## 替换资源

在事件循环外解码。在应用结果前，将请求标识和节点当前绑定的资源比较。即使句柄仍有效，资源地址或字节也可能已变化。可以让两个请求按相反顺序完成，检查较早的结果是否覆盖了新图像。

[布局、尺寸与溢出](layout.zh-CN.md) · [外部窗口与位图表面](surfaces.zh-CN.md)
