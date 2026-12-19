# 绘制模式和渲染后端

[文档目录](README.zh-CN.md) · [English](path-submission.md) · [动态图表示例](../crates/ruvis/examples/path_frames.rs)

按应用需要保存的数据选择绘制模式，按运行环境独立选择场景渲染后端。`ui` 特性提供版本 1 的 `path-submission`。软件渲染仍是默认路径。桌面 GPU 提交需要 `gles` 特性和 ANGLE 运行库，浏览器需要 `webgl2` 特性及可用的 WebGL2 宿主。

## 状态归属

| 模式 | 更新间保留的内容 | 提交方式 |
| --- | --- | --- |
| Scene | 节点、布局、焦点、输入、损伤 | 独立视觉节点和现有的文字、图片、图层缓存 |
| [Drawing](drawing.zh-CN.md) | 图形索引、相机、可见瓦片 | `sync_paths` 按绘制顺序重建脏瓦片 |
| [Canvas2D](canvas.zh-CN.md) | 变换、裁剪、路径、状态栈和累计笔迹 | `recording` 配合 `sync` 向固定尺寸叶节点提交命令快照 |

[公共绘制层](../crates/ruvis/src/ui/primitives.rs) 保存不可变几何及其放置矩阵。填充和描边轮廓共享非零环绕及奇偶填充规则。普通场景矢量节点可直接使用自身的形状集合。批量提交只需引用几何并附加矩阵。软件使用 tiny-skia，桌面 GLES 和 WebGL2 共用边数据图集、实例化四边形和 4 × 4 覆盖率着色器。着色器先处理瓦片边界，再将位置逆变换至几何局部空间。相机变化可复用几何，图集容量不足时允许淘汰条目。

文字整形复用现有字体系统。画布文字轮廓可作为路径提交，场景标签继续使用字形渲染和缓存。图片共享图像资源，场景统一处理祖先裁剪和组图层合成。画布和保留绘图在需要隔离时共用 CPU 图层滤镜。各模式独立管理文字、图像、失效和对象语义。无需强制构建整棵树的命令列表或重复维护图形对象索引。

## 提交画布

```rust
use ruvis::ui::{Canvas2D, Scene, Visual, canvas::Brush, taffy::prelude::*};

let mut scene = Scene::new(320, 160, 1.).unwrap();
let leaf = scene.append(scene.root(), Style {
    size: Size { width: length(320.), height: length(160.) },
    ..Default::default()
}, Visual::Empty).unwrap();
let mut canvas = Canvas2D::recording(320, 160).unwrap();
canvas.state.fill = Brush::Solid([20, 110, 160, 255]);
canvas.fill_rect([8., 8., 100., 60.]);
let submission = canvas.sync(&mut scene, leaf).unwrap();
let stats = scene.render().unwrap();
```

物理画布尺寸应等于叶节点逻辑尺寸乘以场景缩放。比例变化后重新提交。提交后的快照不受后续编辑影响。调用 `reset` 开始新帧，或在单位矩阵、无裁剪的条件下清除整幅画布，保留样式和当前路径。每次同步会替换叶节点视觉内容，未变化时应跳过同步。

| 操作 | 提交表示 |
| --- | --- |
| 纯色源覆盖、描边、虚线、文字轮廓，全局透明度为 1，无局部裁剪和滤镜 | 直接提交路径，支持变换和颜色自身的透明度 |
| `accelerated` 的渐变、位图、裁剪、混合、局部清除和有界滤镜 | [隔离批次](canvas.zh-CN.md#gpu-隔离绘制)，超限使用位图 |
| `recording` 的图案、渐变、图片、全局透明度、特殊混合、局部裁剪绘制、滤镜、阴影、局部清除或像素写入 | 将前序命令重放至 CPU 位图，继续在位图上绘制，直到重置或完整清除 |
| 查询像素、快照或结束绘制 | 按需重放至 CPU 像素，查询和快照后仍可继续记录 |
| 普通源覆盖且组透明度为 1 的保留图形 | 每个脏瓦片直接提交路径 |
| 源覆盖瓦片包含局部滤镜、裁剪或组透明度 | [按绘制顺序分段提交](gpu-pipeline.zh-CN.md)，需要时使用隔离层 |
| 混合依赖目标颜色或超出分段上限 | 整瓦片光栅化以保留顺序 |

记录器按命令顺序缓存最多 128 条小路径。超过 4096 个操作、65536 条非水平边或单条路径超过[矢量限制](vectors.zh-CN.md)时，切换到位图。`Canvas2D::new` 和 `Drawing::sync` 仍走软件位图。像素查询返回软件重放结果。曲线与亚像素边界上的 GPU 抗锯齿可能存在差异，需要精确 GPU 结果时应显式读回帧缓冲区。

## 宿主元素映射

标签和脚本绑定由宿主实现。Ruvis 接收 Rust 对象与场景句柄。

| 元素 | 归属与接入 |
| --- | --- |
| `<canvas>` | 即时绘图。脚本按顺序操作一个 Canvas2D 上下文，更新后用 `sync` 提交给叶节点。 |
| `<drawing>` | 独立的保留式绘图视口。脚本通过稳定 ID 修改 Drawing 对象，使用 `sync_viewport` 直接挂载，无需先导出位图。图形对象无需对应的子标签或 UI 节点。 |
| `<surface>` | 外部渲染来源。Window、Bitmap、Texture 分别沿用现有绑定和资源生命周期。 |

## 挂载原生绘图视口

外层负责样式、边框、内边距、裁剪和事件。为 Drawing 分配一个独占、尺寸受约束、无边框、无内边距和滚动条的内层容器，开启双轴裁剪。宿主在布局属性写入后、渲染前调用 `drawing.sync_viewport(&mut scene, host, camera)?`。它解析布局，按逻辑尺寸向上取整覆盖末端的部分像素，复用 `sync_paths`。完全被裁剪或隐藏时返回 `None`，保留待更新图形。一个 Drawing 同时管理一个挂载点。

收到场景事件后，将逻辑坐标传给 `drawing.viewport_point(&scene, point)`，再用 `drawing.hit(world)` 查询图形。点转换检查祖先裁剪，遮挡与事件路由仍由宿主负责。对象、相机、比例或布局变化时，宿主应唤醒窗口并在界面线程同步。删除视口节点之前调用 `drawing.detach(&mut scene)?`。解除挂载后仍可复用图形对象。

## 选择并核实渲染后端

- 使用 `Scene::render` 执行软件渲染。单凭路径提交记录无法证明硬件执行。
- 桌面窗口可启用 ANGLE。连续离屏帧可保留一个 `AngleRenderer::new(adapter)`，调用 `render(&mut scene, false)`。需要 CPU 端完整画面时传入 `true`。单次接口 `render_angle` 始终读回，离屏失败返回错误。
- 每个浏览器上下文保留独立的 `WebGlRenderer`。切换软件前先解除绑定，丢失上下文后重新创建。通过浏览器宿主查询实际渲染器。软件 WebGL 实现无法证明硬件加速。

`gpu_paths` 记录实际路径实例，含不同损伤区域的重复绘制。`gpu_upload_bytes` 记录图集上传量，`gpu_layer_bytes` 是其中的 CPU 图层部分。已缓存图片的上传量可能为零。每个路径实例还需传输 144 字节参数。`gpu_readback_bytes` 记录显式帧缓冲读回。`gpu_fallback` 记录桌面呈现回退。GPU 纹理合成仍可能包含 CPU 光栅化，要同时核对 `CanvasSubmission` 以及 `PathFrame` 的脏瓦片统计。

## 复现

```sh
cargo test --locked -p ruvis --features ui --test path_submission
cargo run --release --locked -p ruvis --features gles --example path_frames -- drawing
cargo run --release --locked -p ruvis --features gles --example path_frames -- canvas
python tools/path_frames/build.py
python tools/path_frames/test.py <chromium-executable>
```

在桌面命令后追加十进制 DXGI 适配器 LUID 可选择显卡。Windows 下设置 `RUVIS_TEST_LUID`，将测试特性改为 `--features gles` 并追加 `-- --ignored --nocapture --test-threads=1` 验证直接提交和混合路径。浏览器测试需要 Playwright 和 Pillow。通过 HTTP 提供生成的 `path-frames` 目录，打开 `/?gpu&canvas` 或 `/?gpu&drawing` 查看动画。去掉 `gpu` 使用软件。

示例在 640 × 360 画布上绘制 61 根柱和移动标记线，预热 30 帧后测量 180 次更新。桌面耗时包含更新和提交，排除交换、显示延迟和验证读回。浏览器计时包含向画布呈现，时钟精度可能导致短样本显示为零。进程工作集、图集容量和 WebAssembly 线性内存应分别统计。整数图表要求整幅 RGB 相同，曲线测试单独报告边缘差异并检查内外部像素。

## 资源生命周期与可重复测量

Scene 和 Canvas2D 在线程内共享 SVG 光栅缓存。缓存键包括源对象身份、目标尺寸、变换与采样模式，最多保留 128 项、8 MiB 像素。更大的图像不驻留。位图放大区分源裁切与损伤裁剪，Canvas 图案保留各自的平铺与平滑语义。高斯系数、阴影映射表和渐变阈值在算法一致时共享。线程内最多保留 32 张表，每张最多 4096 个浮点数。

Drawing 每个视口最多保留 16 MiB 像素，单个隔离层不超过 512 × 512 设备像素。修改对象会使对应缓存失效。相机、缩放、视口尺寸、强调色或提交模式变化会清空视口缓存。`PathFrame::reused_layers` 记录本次同步的复用次数，`cached_layer_bytes` 记录驻留像素字节数。分段提交数量见 `mixed_tiles`。

GPU 图集优先复用同尺寸更新槽位，覆盖前先提交仍在排队的引用。空间不足时优先淘汰本帧未使用、尺寸相同且最久未访问的条目，再考虑扩容或重置。计数见 `Stats::gpu_atlas_replacements` 和 `gpu_atlas_resets`。Canvas 指令索引逐字节核对最多 8 个程序，载荷上限 4 MiB。

```sh
cargo run -p ruvis --release --features ui --example paint_bench
cargo build -p ruvis --release --features gles --example paint_bench
python tools/paint_bench.py BEFORE AFTER --rounds 3
```

两个可执行文件使用相同基准源码构建。Windows 可为每个适配器追加一次 `--adapter LUID`，ANGLE 库放在 BEFORE 旁。工具使用同名宿主，交替运行两个版本，在单独的读回轮次比较各后端各场景的 180 帧，原始像素以小端整数保存。原始各轮数据与帧摘要写入 `target/`。输出依次为各轮 P50、P95 提交耗时（纳秒）、总上传字节、峰值图集字节的中位数。四个 128 × 128 场景分别为 Scene 交替显示 SVG、Drawing 在滤镜图层上移动标记、即时 Canvas2D 采样 SVG、加速 Canvas 交替重放两种指令。每项预热 30 帧，计时只覆盖 CPU 更新至提交，不含 GPU 完成等待、呈现与验证读回。
