# Skia 依赖精简与验收

[能力边界](skia-capability-review.zh-CN.md) · [绘制迁移](skia-migration.zh-CN.md) · [图像](images.zh-CN.md)

> 本页是历史快照。当时采用内嵌 ICU。当前 Windows 构建使用外置 `icudtl.dat`，现有依赖数量及迁移范围见[库依赖与 Skia 分工](dependency-audit.zh-CN.md)。

本轮只比较 Ruvis 独立工作树在依赖精简前后的两份源码。两份都已经用 Skia 绘制。对照组是本轮开始时的工作区快照，包含此前尚未提交的绘制和文字迁移。分支名为 `research/skia-cpu`，不能直接用分支起点的提交来复现这组差值。Windows x64、MSVC、Release，未使用上层框架。

## 应用该选择哪些特性

| 配置 | 常规依赖数，前 → 后 | 适用范围 |
|---|---:|---|
| 无默认特性 | 0 → 0 | 几何和损伤计算 |
| `ui-core` | 17 → 10 | CPU 布局、文字及绘制 |
| `window` | 32 → 25 | 精简 CPU 窗口 |
| `ui` | 45 → 19 | 常用静态图像及输入 |
| `desktop` | 89 → 54 | CPU 桌面、剪贴板、无障碍 |
| `vulkan` | 新增，29 | 精简窗口及 Vulkan |
| `skia-gpu` | 93 → 58 | `desktop` 加 `vulkan` |
| `media` | 59 → 36 | 含动画和 AVIF |
| `authoring` | 51 → 22 | 含区域运算及 ICC |
| 全部特性 | 110 → 80 | 联合验证 |

计数来自 `cargo tree --locked --offline -p ruvis -e normal --prefix depth --format "{p}|{f}"`，按目标平台的包名与版本去重，不含根包、开发和构建依赖。Skia 原生归档里的编解码模块不单独计为 Cargo 包。跨平台依赖仍可出现在锁文件中。

### CPU 不需要携带 Vulkan

- [Ruvis 特性表](../crates/ruvis/Cargo.toml) 的 `desktop`、`ui`、`window`、`ui-core` 均不要求 Ganesh、Vulkan 或 `ash`。`vulkan` 开启 [ruvis-skia/native](../crates/ruvis-skia/Cargo.toml)，再由 `ash` 管理实例和设备、`ash-window` 创建平台表面，Skia Ganesh 接手绘制。
- [设备创建](../crates/ruvis-skia/src/device.rs) 在选择 Vulkan 时动态加载 Windows 系统目录下的 `vulkan-1.dll`，请求 Vulkan 1.1。只看 EXE 导入表无法确认运行时是否加载 Vulkan。选用 GPU 时需可用加载器及驱动，应用不附带显卡驱动。
- `skia-bundle` 单独开启原生 Ganesh 和 Vulkan 等特性，以匹配现有预构建包。它本身不启用 Ruvis 的 GPU 设备接口。[历史实验脚本](../tools/software-lab/build_metrics.py) 使用该组合。纯 CPU 应用无需选择该特性。[rust-skia 0.157.0 的 Windows x64 预构建清单](https://github.com/rust-skia/skia-binaries/releases/tag/0.157.0)中，带 WebP 的归档同时带有 Vulkan。若要求包含 WebP 和 SVG、原生归档严格不含 Vulkan，可单独构建对应的 Skia CPU 组合。若同一构建中其他依赖启用 GPU，或者手动指定含 GPU 的 Skia 原生归档，仍须核对实际链接内容。
- SkParagraph 使用 ICU 进行多语言排版。本次 Windows Skia 0.157.0 配置关闭 `embed-icudtl` 时，绑定依旧用 `include_bytes!` 取出数据以备写到磁盘。不能凭这个开关节省数据包的体积。此处保留内嵌 ICU。对照的 Slint 1.19.1 样本由 Parley 和 ICU4X 承担相应工作，见[数据段核验](skia-capability-review.zh-CN.md)。

### WebP 的实际成本

标准 `ui`、`desktop`、`skia-gpu` 启用 WebP。`window` 或 `vulkan` 可按需添加 `png,jpeg,webp`。`skia-webp` 是 `webp` 的别名。开启 WebP 不增加本次 Windows 常规 Rust 依赖数，底层仍有原生编解码成本。

| 同一份 Skia 原生归档，比较关与开 | CPU EXE 增量 | Vulkan EXE 增量 |
|---|---:|---:|
| 图形压力程序 | 17 KiB | 17.5 KiB |
| 调用图片解码 | 17.5 KiB | 17.5 KiB |
| 同时调用图片编码和解码 | 337 KiB | 337 KiB |

另在精简 CPU 程序中，从 `window,png,jpeg` 配不含 WebP 的 `textlayout.tar.gz` 切到 `window,png,jpeg,webp` 配 `webpd.tar.gz`。读取程序从 16,116,736 增至 16,489,472 字节，增加 364 KiB。读写程序从 16,430,080 增至 17,129,984 字节，增加 683.5 KiB。后一个归档还含 SVG、Ganesh、Vulkan 等，以上差值反映两种发包组合。不能把它全部计为 WebP 编解码本身的开销。

同一张 360 × 216 透明渐变图，PNG、JPEG 的 CPU 与 Vulkan 配置解码读回都与基线一致。WebP 的新版 CPU、Vulkan 与旧 Vulkan 三者逐字节相同。对比旧 CPU，77,760 个像素中 62,193 个有变化，非预乘通道平均绝对误差 1.043，最大差 63 发生于 Alpha 为 4 的位置。Alpha 和全不透明像素完全一致，按最近整数换算预乘通道后最大差 1。只验证这一组输入，不承诺不同编码器字节相同。

## 编译、程序体积及模块加载

两个独立、初始为空的目标目录。相同 Cargo 锁定方式、已缓存的 Rust 依赖和预构建 Skia，依次执行 `cargo build -j4 --offline --release --locked -p ruvis --example paint_stress --features skia-gpu`。两个副本的示例入口替换为同一份 `handoff_probe.rs`。不包括联网、重建 Skia C++、PDB 或压缩安装包。分别做一次无改动重建和仅触碰示例源文件的重建。结果为单次受控对照，未清系统文件缓存。

| 项目 | 改造前 | 本轮 |
|---|---:|---:|
| 空目标目录构建 | 91.297 秒 | 61.984 秒 |
| 无改动构建 | 0.313 秒 | 0.266 秒 |
| 示例重编和链接 | 2.719 秒 | 2.156 秒 |
| 标准 CPU 探针 EXE | 19,561,984 字节 | 19,439,104 字节 |
| 标准 Vulkan 探针 EXE | 21,682,688 字节 | 21,544,960 字节 |

这一轮冷构建减少 32.1%。早先存在并发编译、采用 `-j2` 的一组为 160.485 和 162.438 秒，两组环境不同。CPU 探针剔除 GPU 专用调用，两版 CPU 使用同一份入口，GPU 同理。这里是实际调用渲染接口后的静态链接体积，应用选择哪些功能会影响最后结果。本轮两个标准档相差 2,105,856 字节，约 2.01 MiB，包含 GPU 路径、适配和宿主调用。新增加的四个常规 Rust 包为 `ruvis-skia`、`ash`、`ash-window` 和 `libloading`。

普通构建和关闭 Ruvis Vulkan 创建的条件各核对一次，用 `dumpbin /dependents` 检查 EXE，并在本进程树的测试期间采样已加载 DLL。精简 CPU、标准 CPU、标准 GPU 程序选择 CPU，均正常渲染且没有采到 Vulkan 加载器。标准和精简 GPU 程序选择 Vulkan 时均加载 `C:\Windows\System32\vulkan-1.dll` 并报告 NVIDIA GeForce RTX 3060 Laptop GPU。四个 EXE 的导入表均没有硬链接该 DLL。两个 CPU EXE 都没有命中 `vkCreateInstance`、`vkGetInstanceProcAddr`、`vkQueueSubmit`、`VK_KHR_` 及 `vulkan-1.dll` 字节串，两个 GPU EXE 均命中全部五项。静态查找只作为加载记录的旁证。精简组合以 `window` 和 `vulkan` 分别配纯文字、文字加 Vulkan 的预构建归档，功能核对使用独立开发快照，不把它们和标准档相减计算单项成本。

标准 CPU 与 GPU 程序均连续命中完整的 10,824,576 字节 `icudtl.dat`，分别位于偏移 7,147,000 和 8,985,944。其 SHA-256 为 `e1ed8f674bb8449731b79cae956042da59f9ecbd37c8d3f86586a22b4836e5b2`。这部分与 Vulkan 无关。

## 离屏渲染与内存

同机交替顺序执行 24 个进程，每个后端、每个版本 6 个进程。每个进程串行完成四类负载，每类 1280 × 720，预热 16 帧、测量 150 帧。每个单元格汇总 900 帧，取最近秩分位数。从状态更新开始，CPU 计至 `render` 返回，Vulkan 计至 `finish` 返回。计时内要求没有 GPU 回退、没有读回。最后单独读回画面。不计窗口呈现，不代表点击到屏幕的时延。表格和矢量场景含屏外内容，512 个阴影面板每帧修改其中 16 个。每个子进程结束时均未观察到 Cargo、rustc 或 link 进程。

单位为毫秒，每格为 P50 / P99。

| 负载 | CPU 前 | CPU 后 | Vulkan 前 | Vulkan 后 |
|---|---:|---:|---:|---:|
| 百万行虚拟表格 | 2.640 / 4.403 | 2.511 / 4.165 | 3.583 / 5.012 | 3.777 / 5.454 |
| 一万项矢量，部分带模糊 | 0.060 / 2.054 | 0.060 / 2.236 | 1.515 / 3.307 | 1.453 / 3.369 |
| 阴影面板局部更新 | 0.006 / 1.473 | 0.006 / 1.572 | 0.070 / 2.135 | 0.072 / 2.279 |
| Canvas2D | 0.035 / 0.207 | 0.033 / 0.197 | 0.177 / 0.298 | 0.182 / 0.274 |

进程峰值取六次中位数。私有提交约每 15 毫秒采样，短时峰值可能遗漏。工作集采用系统的进程峰值计数，不含独立显存统计。

| 指标 | CPU 前 → 后 | Vulkan 前 → 后 |
|---|---:|---:|
| 采样峰值私有提交 | 13.182 → 14.297 MiB | 123.387 → 126.051 MiB |
| 峰值工作集 | 23.797 → 23.900 MiB | 105.375 → 105.369 MiB |

两种后端共八组末帧各自新旧及六轮间的哈希完全相同。逐像素复核每组差异像素和通道峰值均为零。没有逐帧保存所有中间状态，也没有用 CPU 的图作为 Vulkan 的等价基准。体积和构建时间有收益。内存没有下降，矢量和阴影两组的 P99 均升高，Vulkan 表格的 P99 也升高，不作整体提速结论。

## 验证结果和保留项

- 全工作区全部特性，从 781 通过、43 失败、58 忽略变为 815 通过、43 失败、58 忽略。`ui` 为 664 通过、42 失败、4 忽略，`desktop` 为 748 通过、42 失败、51 忽略。三组对照的失败名称集合分别相同。工作区的 43 个失败中有 24 个在合成测试，另涉及文字、动画、样式、绘制等。没有改低阈值。
- 在默认忽略的 58 个用例中，单独串行运行 51 项窗口及 Vulkan 测试，29 项通过，22 项失败。逐项退出状态与改造前相同。仍有阴影、位图适配、文字、资源驻留和回退等差异。另 6 个压力用例及文件选择器取消测试均通过。桌面设置窗口冒烟通过。Windows 剪贴板图像仅核对内存样本，没有改写用户剪贴板。
- 18 个特性组合通过，含独立 WebP、精简 Vulkan 及标准桌面。格式、严格 Clippy、Rustdoc、文档测试和 17 项验证工具测试通过。编辑器的 UI、桌面定向组各有两项既有失败。编辑器无障碍及设置定向测试通过。
- Chrome 159.0.8154.113，Skia CPU。设置、路径、编辑器通过，1920 × 1080 六组压力样例均成功，末帧与此前哈希逐组相同。Canvas 文字的 `drawingSoftware` 断言、随机 RGBA 和效果矩阵 `(0, 4)` 仍未通过，症状与此前相同。浏览器回归不纳入上述原生计时。
- 路径、描边、区域运算、SVG 绘制、常规静态编解码和 GIF 已交由 Skia。`roxmltree` 保留资源预算及引用检查。当前 Skia 在两帧 APNG 样本中只识别一帧，故 `media` 仍保留 PNG 动画解码与静态 AVIF 依赖。ICC 编辑、原文字素边界和控件方向分析见[保留依据](skia-capability-review.zh-CN.md)。平台窗口、输入、无障碍、剪贴板格式及底层图形设备交接仍由相应适配层处理。

### 本机证据

以下路径位于忽略目录 `target/skia-deps/`。验收记录与构建缓存不进入发布包。

- `before.json`、`ship.json` 和 `deps.json` 记录源码及特性树。冷构建两份工作副本仅替换了相同的示例入口。原生归档 `webpd.tar.gz` 的 SHA-256 为 `a2dbd247fb6c8145826d77fea4653f2e0ebbf6ed61fb4f5d17197e4d9ecf6ee7`。
- `cold/{old,ship}.json`、`isolated.log`、`embedded.json`、`automatic/modules.json` 和 `modules/modules.json` 记录构建、ICU 数据与加载模块。
- `codec-final.log`、`decode-final.log`、`physical.log`、`physical-d.log` 及 `codec/pixels.json` 记录 WebP 实验。
- `paired/series.json`、`paired/pixels.json`、`bench.log` 记录逐帧时间、峰值、末帧及负载检查。功能回归见 `workspace.json`、`workspace-vulkan/results.json`、`extras.json`、`picker.log`、`web-test.log` 和 `browser-stress.log`。此前回归记录位于相邻的 `target/skia-pair/`。
