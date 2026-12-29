# 绘制模式和渲染后端

[文档目录](README.zh-CN.md) · [English](path-submission.md) · [动态图表示例](../crates/ruvis/examples/path_frames.rs)

按应用需要保存的数据选择绘制模式，按运行环境独立选择场景渲染后端。`ui` 特性提供版本 2 的 `path-submission`。软件渲染仍是默认路径。启用 `skia-gpu` 可在桌面使用 Vulkan。浏览器界面仅使用 Skia CPU。

## 状态归属

| 模式 | 更新间保留的内容 | 提交方式 |
| --- | --- | --- |
| Scene | 节点、布局、焦点、输入、损伤 | 独立视觉节点和现有的文字、图片、图层缓存 |
| [Drawing](drawing.zh-CN.md) | 图形索引、相机、可见瓦片 | `sync_paths` 按绘制顺序重建脏瓦片 |
| [Canvas2D](canvas.zh-CN.md) | 变换、裁剪、路径、状态栈和累计笔迹 | `recording` 配合 `sync` 向固定尺寸叶节点提交命令快照 |

[公共绘制层](../crates/ruvis/src/ui/primitives.rs) 保留几何、变换、填充规则与顺序。Skia 在 CPU 表面或通过 Ganesh 执行绘制。

Ruvis 管理文字排版、输入、裁剪与资源寿命。文字可提交 Skia 字形串、轮廓或显式图片。检查时需分别记录提交内容和目标后端。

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
| 源覆盖瓦片包含局部滤镜、裁剪或组透明度 | 按绘制顺序提交记录，需要时使用隔离层 |
| 混合依赖目标颜色或超出分段上限 | 整瓦片光栅化以保留顺序 |

记录器按命令顺序缓存最多 128 条小路径。超过 4096 个操作、65536 条非水平边或单条路径超过[矢量限制](vectors.zh-CN.md)时，切换到位图。`Canvas2D::new` 和 `Drawing::sync` 仍走软件位图。像素查询返回软件重放结果。曲线与亚像素边界上的 GPU 抗锯齿可能存在差异，需要精确 GPU 结果时应显式读回帧缓冲区。

## 宿主元素映射

标签和脚本绑定由宿主实现。Ruvis 接收 Rust 对象与场景句柄。

| 元素 | 归属与接入 |
| --- | --- |
| `<canvas>` | 即时绘图。脚本按顺序操作一个 Canvas2D 上下文，更新后用 `sync` 提交给叶节点。 |
| `<drawing>` | 独立的保留式绘图视口。脚本通过稳定 ID 修改 Drawing 对象，使用 `sync_viewport` 直接挂载，无需先导出位图。图形对象无需对应的子标签或 UI 节点。 |
| `<surface>` | 使用[位图帧或 Windows 原生子窗口](surfaces.zh-CN.md)。只有位图帧参与场景合成。 |

## 挂载原生绘图视口

外层负责样式、边框、内边距、裁剪和事件。为 Drawing 分配一个独占、尺寸受约束、无边框、无内边距和滚动条的内层容器，开启双轴裁剪。宿主在布局属性写入后、渲染前调用 `drawing.sync_viewport(&mut scene, host, camera)?`。它解析布局，按逻辑尺寸向上取整覆盖末端的部分像素，复用 `sync_paths`。完全被裁剪或隐藏时返回 `None`，保留待更新图形。一个 Drawing 同时管理一个挂载点。

收到场景事件后，将逻辑坐标传给 `drawing.viewport_point(&scene, point)`，再用 `drawing.hit(world)` 查询图形。点转换检查祖先裁剪，遮挡与事件路由仍由宿主负责。对象、相机、比例或布局变化时，宿主应唤醒窗口并在界面线程同步。删除视口节点之前调用 `drawing.detach(&mut scene)?`。解除挂载后仍可复用图形对象。

## 选择并核实渲染后端

- 使用 `Scene::render` 执行软件渲染。单凭路径提交记录无法证明硬件执行。
- [Vulkan 窗口](skia-gpu.zh-CN.md)使用 `scene.prefer_skia_gpu(true)`。连续离屏绘制保留一个 `SkiaGpuRenderer::new(adapter)`，调用 `render(&mut scene, false)`。需要 CPU 副本时传 `true`。单次调用 `render_skia_gpu()` 总会读回。离屏失败返回错误。
- [浏览器宿主](web-settings.zh-CN.md)通过 Canvas 2D 显示 Skia CPU 像素。

在此分支上，`gpu_paths` 统计 GPU 画布重放的矢量记录，同一记录可能经过多次损伤重绘。几何预算按逻辑单元计算。传输量需按驱动实测。用 `CanvasSubmission` 和 `PathFrame` 核对源数据，按适配器和实际提交确认硬件，按读回检查像素。

## 复现

```sh
cargo test --locked -p ruvis --features ui --test path_submission
cargo run --release --locked -p ruvis --features skia-gpu --example path_frames -- drawing
cargo run --release --locked -p ruvis --features skia-gpu --example path_frames -- canvas
python tools/path_frames/build.py
python tools/path_frames/test.py <chromium-executable>
```

Windows 下在桌面命令后追加十进制 DXGI 适配器 LUID 可选择显卡。Windows 下设置 `RUVIS_TEST_LUID`，将测试特性改为 `--features skia-gpu` 并追加 `-- --ignored --nocapture --test-threads=1` 验证直接提交和混合路径。浏览器测试需要 Playwright 和 Pillow。通过 HTTP 提供生成的 `path-frames` 目录，打开 `/?canvas` 或 `/?drawing` 查看动画。

示例在 640 × 360 画布上绘制 61 根柱和移动标记线，预热 30 帧后测量 180 次更新。桌面耗时包含更新和提交，排除交换、显示延迟和验证读回。浏览器计时包含向画布呈现，时钟精度可能导致短样本显示为零。进程工作集、设备内存和 WebAssembly 线性内存应分别统计。整数图表要求整幅 RGB 相同，曲线测试单独报告边缘差异并检查内外部像素。

## 资源生命周期与可重复测量

Scene 和 Canvas2D 在线程内共享 SVG 光栅缓存。缓存键包括源对象身份、目标尺寸、变换与采样模式，最多保留 128 项、8 MiB 像素。更大的图像不驻留。位图放大区分源裁切与损伤裁剪，Canvas 图案保留各自的平铺与平滑语义。Skia 执行模糊、阴影和渐变。Ruvis 只提供滤镜参数，不保留光栅查找表。

Drawing 每个视口最多保留 16 MiB 像素，单个隔离层不超过 512 × 512 设备像素。修改对象会使对应缓存失效。相机、缩放、视口尺寸、强调色或提交模式变化会清空视口缓存。`PathFrame::reused_layers` 记录本次同步的复用次数，`cached_layer_bytes` 记录驻留像素字节数。分段提交数量见 `mixed_tiles`。

原图集计数无法衡量 Ganesh 的分配或缓存命中。提交计数与资源用量要分别核对。

```sh
cargo run -p ruvis --release --features ui --example paint_bench
cargo build -p ruvis --release --features skia-gpu --example paint_bench
python tools/paint_bench.py BEFORE AFTER --rounds 3
```

两个可执行文件使用相同基准源码构建。Windows 可为每个适配器追加一次 `--adapter LUID`。工具使用同名宿主，交替运行两个版本，在单独的读回轮次比较各后端各场景的 180 帧，原始像素以小端整数保存。原始各轮数据与帧摘要写入 `target/`。输出依次为各轮 P50、P95 提交耗时（纳秒）、总上传字节、峰值图集字节的中位数。四个 128 × 128 场景分别为 Scene 交替显示 SVG、Drawing 在滤镜图层上移动标记、即时 Canvas2D 采样 SVG、加速 Canvas 交替重放两种指令。每项预热 30 帧，计时只覆盖 CPU 更新至提交，不含 GPU 完成等待、呈现与验证读回。
