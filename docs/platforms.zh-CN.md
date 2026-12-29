# 平台后端与运行检查

[文档导航](README.zh-CN.md) · [English](platforms.md)

默认构建只包含几何核心。`desktop` 提供软件窗口。`skia-gpu` 包含桌面支持，应用调用 `scene.prefer_skia_gpu(true)` 请求 Skia Ganesh 使用 Vulkan 1.1。通过实际呈现帧的 `Stats::gpu_renderer` 和 `gpu_fallback` 核对后端。参见 [Skia GPU 部署](skia-gpu.zh-CN.md)。

下表中的桌面运行时要求只适用于 Vulkan。CPU 窗口无需 Vulkan 驱动。

| 目标 | 运行时 | 窗口要求 |
| --- | --- | --- |
| Windows | 系统 `vulkan-1.dll` 与 Vulkan 驱动 | Win32 表面。仅 Windows 支持 DXGI LUID 选择。 |
| Linux | `libvulkan.so.1` 与驱动清单 | 与当前显示连接匹配的 Xlib、XCB 或 Wayland 表面扩展 |
| macOS | `libvulkan.dylib` 与 MoltenVK 等可移植驱动 | 主线程 AppKit 视图上的 Metal 表面 |
| 浏览器 | Emscripten 上的 Skia CPU | 用 Canvas 2D 显示像素 |

## Windows MSVC 运行时

最终可执行程序选择 C 运行时（CRT）的链接方式。安装版沿用 Rust 默认的动态 CRT，安装程序需考虑目标机器的运行时依赖。便携版可显式选择静态 CRT。UI 编译方式、渲染后端、构建配置和体积优化均可独立选择。

在两个干净的应用构建终端中分别验证。仅在便携版终端中先设置 `$env:RUSTFLAGS = '-C target-feature=+crt-static'`。应用已有 Rust 编译参数时，将该选项合并到已有配置。两次构建均显式指定目标，避免影响宿主工具。

```powershell
cargo build --locked --target x86_64-pc-windows-msvc -p ruvis --features desktop --example settings
$exe = 'target/x86_64-pc-windows-msvc/debug/examples/settings.exe'
dumpbin /dependents $exe
& $exe --smoke
```

每次重新构建前先检查当前产物。冒烟测试会呈现窗口、局部重绘开关并验证窗口缩放。静态 CRT 产物仍可加载系统 DLL。在干净的目标系统上单独核查 Vulkan 加载器与驱动。

## 验证原生路径

检查特性隔离时使用独立的构建目录。运行 GPU 探针前先安装 Vulkan 1.1 驱动。加载器检查只解析入口函数，随后两条命令实际检查设备创建和窗口呈现。

```sh
cargo check --locked -p ruvis --no-default-features
cargo run --locked -p ruvis --example platform_probe --features desktop
cargo run --locked -p ruvis --example platform_probe --features desktop -- --window
cargo build --locked -p ruvis --example platform_probe --features skia-gpu
python tools/platform/stage.py
cargo run --locked -p ruvis --example platform_probe --features skia-gpu
cargo run --locked -p ruvis --example platform_probe --features skia-gpu -- --window
```

[探针](../crates/ruvis/examples/platform_probe.rs)绘制三个互相重叠的不透明矩形，核对全部 15,360 个 RGB 像素。离屏模式读取保留的画布。窗口模式要求呈现回调，并开启诊断读回。验证桌面合成器的最终结果时需另行采集客户区。

按执行顺序合并两次 GPU 探针日志，用 `python tools/gpu_probe.py renderer.log` 核对两次渲染器名称和像素结果。交互表格可运行 `cargo run --locked -p ruvis --features skia-gpu --example grid -- --skia-gpu`。Windows 上还可以运行 `cargo run --locked -p ruvis --features skia-gpu --example skia_gpu -- --verify` 启动[交互式渲染检查](../crates/ruvis/examples/skia_gpu.rs)。

## 解读渲染器日志

窗口要求所选图形队列支持呈现、设备支持交换链且提供兼容的 RGBA8 或 BGRA8 UNORM 格式。离屏检查不覆盖这些条件。先核实驱动清单与加载器搜索路径。分发时保留许可说明，macOS 应用内的动态库需按要求签名。

[平台工作流](../.github/workflows/platforms.yml)在托管 Windows 和 Linux 上编译、链接 GPU 探针。三平台运行桌面软件探针，macOS 通过 MoltenVK 运行 Vulkan，Linux 单独运行 CPU Vulkan 诊断，浏览器运行两组验证。常规发布要求同一提交的 API documentation 和 Release platforms 均通过。

仅在 CPU 诊断中设置 `RUVIS_ALLOW_SOFTWARE_VULKAN=1`。它允许使用 CPU 设备，实际选择 Lavapipe 还需用 `VK_DRIVER_FILES` 指定驱动清单。用 `python tools/gpu_probe.py renderer.log --device lavapipe` 核对两份日志。软件驱动、虚拟化设备与物理硬件结果分开报告。

硬件验收时，在可信版本上手动触发[硬件专项](../.github/workflows/hardware.yml)，选择带有 `ruvis-gpu` 和 Windows、Linux 或 macOS 标签的专用自托管运行器。需交互桌面、Python、Bash 和平台 Vulkan 运行时，Linux 另需 `vulkaninfo`。保留离屏和窗口渲染器日志、适配器与驱动信息。历史 ANGLE 记录只覆盖旧版后端。

## 浏览器

```sh
cargo build --locked -p ruvis --example platform_probe --target wasm32-unknown-unknown
python tools/platform/browser.py /path/to/chrome target/wasm32-unknown-unknown/debug/examples/platform_probe.wasm
```

无依赖的基础探针核对 Canvas 2D 的三条填充指令和 15,360 个不透明 RGBA 像素。此探针只覆盖几何、填充与读回。

实际界面使用 `wasm32-unknown-emscripten` 运行[浏览器设置示例](web-settings.zh-CN.md)。浏览器宿主显示 Skia CPU 像素。基础几何探针之外还需单独检查文字、输入和滚动。

[WebAssembly 与浏览器输入](web-settings.zh-CN.md) · [Skia GPU 部署](skia-gpu.zh-CN.md) · [未实现与未验证能力](limitations.zh-CN.md)
