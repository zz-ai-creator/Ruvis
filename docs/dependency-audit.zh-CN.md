# Ruvis 库依赖与 Skia 分工

这份清单以 `research/skia-cpu` 的 `6182287` 为对照，按当前分支的 Cargo 特性和源码核对。Skia 版本为 `0.157.0`。历史体积与耗时见[上一次精简记录](skia-dependency-results.zh-CN.md)。安装包、原生 SDK 和 Cargo 包数分别核算。

## 应用选择

默认核心和 `texture` 没有常规 Cargo 依赖。需要排版和离屏绘制时从 `ui-core` 开始，需要窗口时从 `window` 开始。两者都能单独加图像特性。需要剪贴板、无障碍和常用静态图像时选 `desktop`，还要原生 Vulkan 呈现时选 `skia-gpu`。`skia-bundle` 用于匹配预编译归档，不代表已创建 GPU 设备。

下表为每种目标的常规依赖数。箭头左边为改动前，右边为改动后。单值表示数量不变。按包名与版本去重，包含常规边指向的过程宏及其常规依赖，排除根包、开发依赖和仅构建期出现的包。

| 特性 | Windows x64 | Linux x64 | macOS arm64 |
|---|---:|---:|---:|
| 默认核心、`texture` 各自 | 0 | 0 | 0 |
| `ui-core` | 18 | 10 | 10 |
| `svg`、`ui` 各自 | 27 | 19 | 19 |
| `window` | 33 | 76 → 69 | 44 |
| `desktop` | 62 | 168 → 162 | 79 |
| `vulkan` | 37 | 79 → 72 | 55 |
| `skia-gpu` | 66 | 171 → 165 | 89 |
| `authoring` | 30 | 22 | 22 |
| `animation` | 18 | 10 | 10 |
| `apng` | 31 | 24 | 24 |
| `avif` | 21 | 13 | 13 |
| `media` | 43 | 36 | 36 |
| `inspector-live` | 39 | 80 → 73 | 51 |
| 全部特性 | 87 | 177 → 171 | 100 |

`desktop` 的直接常规依赖数在三个目标上分别是 13、11、11。Windows 的 `ui-core` 多出 `sha2` 和相关依赖，用于[外置 ICU 文件](icu.zh-CN.md)的完整性校验。早期使用内嵌数据时统计的包数与体积不适用于本版。

## 直接依赖与用途

[主清单](../crates/ruvis/Cargo.toml)控制平台和特性边界。下列各项只有在对应功能启用时才会进入构建。

| 入口 | 库 | 职责及替换条件 |
|---|---|---|
| `ui-core` | `taffy` | Flex、Grid、Block、浮动布局与测量。Ruvis 管节点身份、视口和布局失效，Skia 提供字形度量。 |
| `skia-cpu` 与 `ui-core` | `skia-safe`、`bytemuck` | 绘制、编解码与安全像素切片转换。使用锁定的 Skia，保留主 crate 禁止 unsafe 的约束。 |
| Windows `ui-core` | `skia-bindings`、`sha2` | 前者是直接构建依赖，也由 `skia-safe` 间接引入。后者用于构建和运行期。构建提取匹配的 ICU 数据，运行时在 EXE 同目录校验 `icudtl.dat`。 |
| `ui-core` | `unicode-segmentation`、`unicode-bidi` | 原文编辑需要排版前的字素边界，行内控件需要方向类和双向次序。SkParagraph 的排版后字形查询不能覆盖这两项。[复现条件](skia-capability-review.zh-CN.md) |
| `svg` | `roxmltree` | 过滤重复 ID、限制局部引用展开、区分缺省尺寸和显式百分比。Skia DOM 承担实际绘制。只有能在展开前执行同等检查时才可移除。 |
| `animation`、`apng`、`avif` | Skia Codec、`image` 的 PNG 子集、`avif-rust` | GIF 与动画 WebP 已用 Skia。本轮直接调用 Skia PNG 解码器复核，双帧 APNG 样本只报告 1 帧，静态 AVIF 缺少可用入口。替换前需通过[显示帧、时序和预算测试](../crates/ruvis/tests/media.rs)。 |
| `authoring` | `moxcms` | 公开的 ICC 编辑、编码和各通道曲线往返仍需独立支持。PDF 输出和 PathOps 已用 Skia。`image` 也可能间接引入 `moxcms`。 |
| `window` | `winit`、`softbuffer`、Windows 的 `ruvis-surface-win` | 事件、原生窗口、软件呈现和子窗口。[Windows 适配层](../crates/ruvis-surface-win/Cargo.toml)使用 `raw-window-handle` 和 `windows-sys`。 |
| `vulkan` | `ruvis-skia` | [驱动层](../crates/ruvis-skia/Cargo.toml)复用 `winit`、`bytemuck` 和 Skia Ganesh，另用 `ash` 与 `ash-window` 处理设备和窗口表面。 |
| `clipboard`、`clipboard-image` | Windows 的 `clipboard-win`，其他目标的 `arboard` | 平台格式注册、读写与所有权。Linux、macOS 的位图剪贴板仍可通过 `arboard` 引入 `image`。 |
| `accessibility` | `accesskit`，Windows 的 `ruvis-accesskit-windows` 或其他目标的 `accesskit_winit` | 语义树与原生无障碍桥。绘制库不能提供控件语义。 |
| `inspector`、`inspector-live` | `serde_json`、非 Wasm 的 `getrandom` | 检查器消息和实时连接所需随机数。`ruvis-inspector` 是独立工具。 |

## 本轮减掉了什么

- `softbuffer 0.4.8` 保留 X11、Wayland 及两者的动态加载。Ruvis 从 winit 创建表面，不接收裸 DRM 句柄，关闭了 KMS。主锁文件去掉 `drm`、`drm-ffi`、`drm-fourcc`、`drm-sys`、`linux-raw-sys 0.9.4` 和 `bytemuck_derive`。Linux `window` 的常规依赖中还少了 `syn 3`，构建期仍会使用。`desktop` 的 SVG 过程宏仍需要它。
- `roxmltree 0.21.3` 保留 `std`，关闭源码范围记录 `positions`。Windows x64 Release 独立解析 10 万个矩形，每个元素有 4 个属性，包含输入文本的进程为起点，保留 DOM 后测量增量。交替运行每版 6 个进程，私有提交中位数 34.40 → 23.70 MiB，工作集增量 34.39 → 23.71 MiB。只测 XML 解析，不含 Skia 录制、栅格化和应用常驻内存。
- 去掉由 `pdf` 已经启用的重复 `jpeg` 声明、`skia-bundle` 经 `ui-core` 已启用的 `textlayout` 以及空的 Linux 配置段。保留 Ruvis 用户侧的 `jpeg` 开关。三平台各 16 组统计中，Skia 的实际特性不变。以后调整 SDK 时，要同时复查构建依赖、常规依赖、GPU 适配库和原生归档键。
- [对照工具](../tools/software-lab/build_metrics.py)遇到相邻 Ruvue 按路径引用内置 Ruvis 时，给 Fluent 两个样本传入当前工作树的 Cargo 覆盖参数。避免同一版本来自两个路径，也避免拿内置副本测本分支。Slint 对照保留自己的锁文件。两个 Fluent 样本、`software-lab` 及其 `text` 子项目均通过 Windows 离线锁定 `cargo check`，未启动样本窗口。

## Ruvis 自行实现的部分

| 位置 | 处理方式 | Ruvis 仍需保留的逻辑 |
|---|---|---|
| [矩形边界](../crates/ruvis/src/ui/graphics.rs) | 本轮统一用 `Matrix::map_rect`，替代[合成](../crates/ruvis/src/ui/composition.rs)、[相交](../crates/ruvis/src/ui/intersection.rs)、[绘图索引](../crates/ruvis/src/ui/drawing/spatial.rs)和[表面布局](../crates/ruvis/src/ui/surface.rs)中的四角遍历。 | 损伤区域向外取整、边接触的零尺寸、DPI 转换。精确交点仍要使用旋转后的四个顶点。 |
| [Windows 剪贴板图片](../crates/ruvis/src/desktop/devices/win_clipboard/image.rs) | 本轮 PNG 与 DIB 共用同一个 Skia Pixmap，由 `read_pixels` 转换直通 RGBA 到直通 BGRA，去掉逐像素交换。 | DIBV5 文件头、正高度的反向行序、尺寸和容量限制、Windows 剪贴板协议。 |
| [Canvas 几何分类](../crates/ruvis/src/ui/primitives/analytic.rs) | 本轮删除三角形、平行四边形、二次曲线的冗余坐标和反算系数。Skia 用原始路径回放。 | 保留退化判定、各类型的批处理计费、边缘抗锯齿选择和圆形所需的中心与半径。 |
| [小半径高斯模糊和阴影](../crates/ruvis/src/ui/skia_cpu.rs) | 卷积、模糊和图像合成已由 Skia 执行。可继续对照 `blur`、`drop_shadow_only` 与现有组合。 | 若采样、边缘扩展、分数偏移和背景光晕不能逐像素对齐，继续由 Ruvis 提供核系数及平移矩阵。 |
| [圆角归一化](../crates/ruvis/src/ui/paint.rs)和[渐变](../crates/ruvis/src/ui/skia_cpu/retained/composite.rs) | Skia 已执行 RRect、线性、径向和锥形渐变。可复核其原生归一化能否替代部分预处理。 | 角半径越界一个浮点单位时的相切行为、重复色标、硬边、裁剪与命中边界要保持一致。 |
| [截断斜接](../crates/ruvis/src/ui/graphics/clipped.rs) | 描边和路径并集已用 Skia。普通 Miter 超限时退到 Bevel，不等价于截断。 | 补片几何暂留，待原生连接方式覆盖[现有复现样本](skia-capability-review.zh-CN.md)再删除。 |
| [绘制列表与底图复用](../crates/ruvis/src/ui/skia_cpu/retained.rs) | Skia 提供 Picture、TextBlob、Path 和目标表面。 | 节点身份、绘制次序、旧像素有效性、损伤传播、资源预算、平台提交和失效时机由 Ruvis 管理。 |

下一轮优先在同一 Skia 构建上做模糊、阴影与圆角对照。若要进一步精简库依赖，优先检查原生归档能否按需启用 PDF，再重测 APNG 多帧解码能力。直接删去 `pdf` 会同时改变 JPEG 特性和预编译归档匹配，需独立测试 `ui-core`、`jpeg`、`desktop`、`authoring` 和 GPU 路径。

## 验证和复现

- Windows x64 Skia CPU。50 万组仿射矩形映射与旧四角算法比较，差异 0。提交到源码的定向测试覆盖镜像、旋转、剪切、零宽高和分数坐标。4 种 DPI 下共 12 次合成路径局部刷新和独立全量绘制一致。普通显示列表切换到合成路径时仍会全量失效。
- Windows 剪贴板仅验证内存中的编解码，覆盖奇数宽度、全部 256 个 Alpha 值、全透明像素的颜色及行序。没有写入系统剪贴板。
- 三平台各 23 组 Cargo 特性断言通过。另用同版本和特性组合交叉检查 Linux 的 winit 窗口与 softbuffer 表面创建代码。没有在 Linux 或 macOS 运行原生窗口，也未作 GPU 画面验收。
- 全工作区全特性 857 项通过，43 项失败，59 项忽略。与基线对比新增 3 项通过，其余 956 项状态不变，43 个失败的断言位置与首行不变。严格 Clippy、格式检查和 19 项验证脚本单测通过。

在仓库根目录运行。离线依赖须事先可用，Windows 构建另需匹配的 Skia 归档。统计脚本不编译目标程序。`normal` 记录常规依赖及特性，`additional_build_packages` 是增加 build 边后新出现的包，受构建主机影响。已在常规图出现的包不重复计入。可以用 `--target` 和 `--profile` 限定范围。

```powershell
python -B tools/dependency_report.py --json target/dep-review/after.json
python -B tools/test_verify.py
python -B tools/feature_matrix.py --tree-only
cargo test --locked --offline --workspace --all-features --no-fail-fast
cargo clippy --locked --offline -p ruvis --all-features --tests -- -D warnings
cargo fmt --all -- --check
```

交叉检查时，可在独立终端把 `CARGO_BUILD_TARGET` 设为 `x86_64-unknown-linux-gnu` 或 `aarch64-apple-darwin` 再执行 `--tree-only`。删除该选项会按现有脚本运行对应测试，需能执行该目标的二进制。
