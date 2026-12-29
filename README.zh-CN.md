<p align="center"><img src="assets/branding/icon.svg" width="80" height="80" alt="Ruvis"></p>

# Ruvis

**面向 Rust 的跨平台 UI 与二维图形引擎。**

<sub>由 OpenAI Codex 实现。</sub>

> [!TIP]
> **正在开发原生应用？推荐从 [Ruvue](https://github.com/zz-ai-creator/Ruvue) 开始。**
>
> 用 **Rust 或 JavaScript** 编写应用逻辑，用 Vue 风格的模板和 CSS 设计界面。Ruvue 将支持的 **HTML 标签和 CSS** 编译为原生界面元素和样式，由 Ruvis 用 Rust 直接渲染。桌面应用无需 WebView。
>
> 我们的目标是让同样的 HTML 标签和 CSS 在 Ruvue 原生界面中呈现**与 Chrome 一致的视觉效果**，从文字换行、元素间距到边框和阴影。
>
> **UI 热重载**让你在 Rust 应用运行时修改模板和样式。保存后即可看到变化，无需重新编译 Rust，并保留 Rust 应用状态。
>
> [了解 Ruvue →](https://github.com/zz-ai-creator/Ruvue)

用 Ruvis 开发原生应用、交互式图形和专业编辑器，也可以把它接入 UI 框架，负责渲染和输入。同一个应用可以组合使用保留式 UI 树、带空间索引的矢量对象和即时绘图。

**长期目标是[与 Chrome 实现视觉对齐](docs/architecture.zh-CN.md#与-chrome-实现视觉对齐)。** 在同等渲染条件下，Ruvis 致力于让布局、文字和二维图形的渲染结果与 Chrome 逐像素一致。

[English](README.md) · [快速开始](#运行设置示例) · [技术文档](docs/README.zh-CN.md) · [示例源码](crates/ruvis/examples) · [crates.io](https://crates.io/crates/ruvis) · [已发布版本的 API](https://docs.rs/ruvis/latest/ruvis/)

## 实际效果

| [原生界面](crates/ruvis/examples/settings.rs) | [二维虚拟表格](crates/ruvis/examples/gallery.rs#L35) |
| :--- | :--- |
| ![设置页中的 SVG 风景图、强调色和开关](assets/showcase/settings.png) | ![冻结表头及第 724313 行附近的选区](assets/showcase/grid.png) |
| 编辑文本、切换强调色，或滚动浏览十万条事件。 | 在 100 万行 × 100 列的数据中冻结表头、选择区域。 |
| **[Canvas2D 即时绘图](crates/ruvis/examples/gallery.rs#L115)** | **[Drawing 保留式绘图](crates/ruvis/examples/gallery.rs#L178)** |
| ![青色与品红渐变波形交叠](assets/showcase/canvas.png) | ![独立变换的图形组组成三层等距插图](assets/showcase/drawing.png) |
| 用渐变和不同透明度绘制 84 条波形路径。 | 将独立定位的图形组组合成分层插图。 |
| **[富文本排版](crates/ruvis/examples/gallery.rs#L260)** | **[路径运算与压感笔迹](crates/ruvis/examples/gallery.rs#L330)** |
| ![段落中的内联波形图标与高亮文字](assets/showcase/document.png) | ![两条变宽笔迹穿过布尔运算生成的图形](assets/showcase/pen.png) |
| 在段落中混排不同字重和颜色的文字，插入图形对象。 | 对路径执行布尔运算，根据压力和倾斜采样改变笔迹宽度。 |

六张图均由 Ruvis 软件渲染器直接输出，分辨率为 880 × 566。运行 `python tools/showcase.py` 可[复现这些图片](docs/showcase.zh-CN.md)。需要交互时，可运行[设置](#运行设置示例)、[表格](crates/ruvis/examples/grid.rs)或[绘图](crates/ruvis/examples/drawing.rs)示例。

## 能力概览

| 领域 | 支持内容 |
| --- | --- |
| [布局](docs/layout.zh-CN.md)与[样式](docs/style-api.zh-CN.md) | Flexbox、Grid、块布局、浮动、尺寸约束、圆角边框、渐变、阴影、裁剪 |
| [动画](docs/motion.zh-CN.md)与[合成](docs/application.zh-CN.md) | 关键帧、弹簧、过渡、透明度遮罩、模糊、颜色矩阵与混合模式。 |
| [列表](docs/lists.zh-CN.md)与[表格](docs/grid.zh-CN.md) | 惯性滚动、吸附、嵌套滚动、单元格复用、可变行高列宽、冻结行列 |
| [文字](docs/text.zh-CN.md)与[编辑](docs/editor.zh-CN.md) · [文字引擎与大规模文档编辑](docs/text-engine.zh-CN.md) | Unicode 排版、字体回退、选区、撤销与重做、单行及多行编辑、输入法预编辑 |
| [专业创作](docs/authoring.zh-CN.md) · 可选 | 富文本段落、双向光标导航、可变字体、可见段落排版、路径运算、压感笔迹、图像金字塔 |
| [图像](docs/images.zh-CN.md)与[输出](docs/authoring.zh-CN.md) | PNG、JPEG、SVG、WebP。可选 GIF、APNG、动画 WebP、静态 AVIF、ICC 转换、矢量 SVG 路径、光栅页面导出和打印回调。 |
| [输入](docs/devices.zh-CN.md)与[无障碍](docs/accessibility.zh-CN.md) | 键盘、鼠标、触摸、数位笔、手势、拖放、剪贴板、焦点、语义角色与 AccessKit |
| [窗口](docs/desktop.zh-CN.md)与[外部渲染](docs/surfaces.zh-CN.md) | 多窗口、对话框、弹层、DPI 变化和位图帧。Windows 另支持原生子窗口。[纹理协议](docs/textures.zh-CN.md)只管理所有权。 |

## 三种绘制模式

| 模式 | Ruvis 管理的状态 | 典型用途 |
| --- | --- | --- |
| [Scene](docs/architecture.zh-CN.md) | UI 节点、布局、事件与损伤区域 | 表单、面板、应用窗口 |
| [Drawing](docs/drawing.zh-CN.md) | 对象标识、空间索引、相机与瓦片缓存 | 关系图、选择工具、可缩放编辑器 |
| [Canvas2D](docs/canvas.zh-CN.md) | 当前绘图状态、路径与画布像素 | 图表、自定义控件、自由绘画 |

一个场景可以同时挂载 Drawing 视口和 Canvas2D 画布。三者复用[基础绘制能力](docs/path-submission.zh-CN.md)。具体操作可能直接提交几何数据、合成已光栅化的图层，或使用软件渲染。可通过 [Skia GPU 诊断](docs/skia-gpu.zh-CN.md)区分实际路径。

## 平台支持

| 平台 | 软件渲染 | 可选 GPU 后端 |
| --- | --- | --- |
| Windows | 桌面 | Skia Ganesh 使用 Vulkan 1.1 |
| Linux | 桌面 | Skia Ganesh 使用 Vulkan 1.1，窗口需支持 X11 或 Wayland 表面 |
| macOS | 桌面 | Skia Ganesh 使用 Vulkan 1.1，需 MoltenVK 等可移植驱动 |
| 浏览器 | WebAssembly 使用 Skia CPU，在 Canvas 2D 上显示 | 无 |

桌面窗口默认使用软件渲染。启用 `skia-gpu` 特性并调用 `scene.prefer_skia_gpu(true)` 即可请求 Vulkan。通过呈现帧的 `Stats::gpu_renderer` 和 `Stats::gpu_fallback` 核对实际路径。详见[平台验证](docs/platforms.zh-CN.md)、[部署指南](docs/skia-gpu.zh-CN.md)与[能力限制](docs/limitations.zh-CN.md)。

安装 Vulkan 驱动后可运行[交互表格示例](crates/ruvis/examples/grid.rs)。

```sh
cargo run --locked -p ruvis --features skia-gpu --example grid -- --skia-gpu
```

## 性能实测

以下数据来自软件渲染。关联报告中的历史 ANGLE 数据对应旧版桌面后端。Vulkan 性能需单独测量。

Windows x64，Core i7-11800H，Release 构建，软件渲染。每项分别取五轮 P50 和 P95 的中位数。离屏耗时包含数据更新与渲染，不含窗口呈现。

| 工况 | P50 | P95 |
| --- | ---: | ---: |
| 十万条事件列表滚动 · 880 × 566 | 0.32 ms | 0.36 ms |
| 百万行表格滚动 · 1080p | 3.22 ms | 5.37 ms |
| 十万采样点归约与曲线绘制 · 1080p | 6.73 ms | 9.05 ms |
| 万个图形中更新一个对象，周期性移动和缩放相机 · 1080p | 0.08 ms | 10.66 ms |
| 512 个阴影面板中更新 16 个 · 1080p | 1.03 ms | 1.64 ms |
| 4K 位图画布局部修改后合成 | 14.44 ms | 18.65 ms |

桌面设置示例从进入 `main` 到首次呈现的中位数为 **71.68 ms**，空闲工作集为 **26.8 MiB**。查看[测量方法、逐轮数据与复现步骤](docs/showcase.zh-CN.md#测量方法)。

## 运行设置示例

建议使用近期稳定版 Rust（示例使用 1.96 或更新版本）并安装系统字体。Linux 桌面还需窗口系统和 Fontconfig。

```sh
git clone https://github.com/zz-ai-creator/Ruvis.git
cd Ruvis
cargo run --locked -p ruvis --features desktop --example settings
```

打开 **General** 体验文字编辑，打开 **Notifications** 体验列表滚动。设置仅保存在内存中。还可从[第一个场景与桌面计数器](docs/start.zh-CN.md)入手，或[在浏览器中运行设置示例](docs/web-settings.zh-CN.md)。

## 选择 Cargo 特性

Windows 程序请将生成的 `icudtl.dat` 与 EXE 一起发行。默认配置面向简体中文、繁体中文和英文，详见[语言选择与发行](docs/icu.zh-CN.md)。

下表描述仓库源码。[已发布的 crate](https://crates.io/crates/ruvis) 可能尚未包含全部特性。

| Cargo 特性 | 启用内容 |
| --- | --- |
| 默认（无特性） | 零依赖、无堆分配的 `no_std` 几何计算与损伤追踪 |
| `ui-core` / `window` | 含文字和 RGBA 缓冲的离屏界面 / 原生软件渲染窗口 |
| `text-input` / `large-editor` | [普通输入与大文档](docs/editor-runtime.zh-CN.md)。`ui` 和 `desktop` 含普通输入，窗口化排版单独启用 |
| `inspector` / `inspector-live` | 可选[离线报告](docs/inspector.zh-CN.md) / [实时诊断与自动化](docs/inspector-depth.zh-CN.md) · [原生 Inspector 与框架调试扩展](docs/inspector-native.zh-CN.md)。监听和截图均需单独启用。 |
| `svg` / `png` / `jpeg` / `webp` | 独立选择图像格式 |
| `animation` | 通过 Skia 解码 GIF 和动画 WebP，包含 `ui-core` 和 `webp` |
| `apng` / `avif` | 分别增加 APNG 或静态 AVIF 解码，两者均启用 `animation` |
| `clipboard` / `clipboard-files` / `clipboard-image` | 系统文本 / 文件列表 / 图片剪贴板 |
| `accessibility` | 系统无障碍桥接 |
| `ui` | Scene、Taffy、Skia Paragraph、Drawing、Canvas2D 与离屏软件渲染 |
| `desktop` | 原生窗口、输入、剪贴板与无障碍 |
| `skia-renderer` | `ui-core` 启用 [Skia 绘制](docs/skia-migration.zh-CN.md)及[文字排版](docs/text.zh-CN.md)。`complex-scripts` 是 `ui` 的别名。|
| `skia-gpu` | 在 `desktop` 上启用可选的 Skia Ganesh Vulkan 1.1 后端 |
| `authoring` / `media` | 文档、图形和导出工具 / `ui` 和全部[动画图像与静态 AVIF 解码器](docs/images.zh-CN.md) |
| `texture` | 仅提供槽位所有权与同步协议，不提供共享纹理导入。 |

常规 `ui`、`desktop` 和 `skia-gpu` 内置 PNG、JPEG、SVG 和 WebP。`media` 增加 GIF、APNG、动画 WebP 和静态 AVIF。`window` 与 `vulkan` 可用于不含上述图像格式的精简窗口。

## 文档与许可

[技术文档](docs/README.zh-CN.md) · [框架接入](docs/integration.zh-CN.md) · [性能分析](docs/profiling.zh-CN.md) · [参与贡献](CONTRIBUTING.md) · [MITNC-1.0 许可](LICENSE)
