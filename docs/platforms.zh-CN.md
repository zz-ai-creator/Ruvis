# 平台后端与运行检查

[文档导航](README.zh-CN.md) · [English](platforms.md)

默认构建只包含几何核心。`desktop` 提供软件窗口。`gles` 在桌面运行时加载 ANGLE，应用通过 `Scene::prefer_angle(true)` 选择。查看实际呈现帧的 `Stats::gpu_renderer` 和 `gpu_fallback`。

| 平台 | 可选后端 | 配套库与条件 |
| --- | --- | --- |
| Windows | ANGLE D3D11 | `libEGL.dll` 和 `libGLESv2.dll`，支持 HWND 和离屏 |
| Linux | ANGLE Vulkan | `libEGL.so` 和 `libGLESv2.so`，需要 Vulkan 加载器、驱动和 X11。暂不支持原生 Wayland 表面 |
| macOS | ANGLE Metal | `libEGL.dylib` 和 `libGLESv2.dylib`，窗口需要主线程上的 AppKit 图层 |
| 浏览器 | WebGL2 | 由浏览器决定图形实现，可能使用软件设备 |

## Windows MSVC 运行时

最终可执行程序选择 C 运行时（CRT）的链接方式。安装版沿用 Rust 默认的动态 CRT，安装程序需考虑目标机器的运行时依赖。便携版可显式选择静态 CRT。UI 编译方式、渲染后端、构建配置和体积优化均可独立选择。

在两个干净的应用构建终端中分别验证。仅在便携版终端中先设置 `$env:RUSTFLAGS = '-C target-feature=+crt-static'`。应用已有 Rust 编译参数时，将该选项合并到已有配置。两次构建均显式指定目标，避免影响宿主工具。

```powershell
cargo build --locked --target x86_64-pc-windows-msvc -p ruvis --features desktop --example settings
$exe = 'target/x86_64-pc-windows-msvc/debug/examples/settings.exe'
dumpbin /dependents $exe
& $exe --smoke
```

每次重新构建前先检查当前产物。冒烟测试会呈现窗口、局部重绘开关并验证窗口缩放。静态 CRT 产物仍可加载系统 DLL。需单独核查 ANGLE 等运行时加载的库，并在干净的目标系统上验证完整安装包。

## 验证原生路径

```sh
cargo check --locked -p ruvis --no-default-features
cargo run --locked -p ruvis --example platform_probe --features desktop
cargo run --locked -p ruvis --example platform_probe --features desktop -- --window
cargo build --locked -p ruvis --example platform_probe --features gles
```

将可信且同一构建、同一架构的 ANGLE 配套库放到可执行文件旁，确认所有间接依赖可用，再执行以下命令。

```sh
cargo run --locked -p ruvis --example platform_probe --features gles
cargo run --locked -p ruvis --example platform_probe --features gles -- --window
```

两种模式都逐像素检查 160 × 96 的非对称场景。窗口模式等待呈现回调，并在 GLES 路径进行诊断读回。结果不包含桌面合成器的最终画面。

常规发布要求同一提交的 API documentation 和 Release platforms 均通过。托管 Windows 和 Linux 检查并链接 GLES，三平台软件绘制、托管 macOS GLES、Linux CPU Vulkan 和两项浏览器测试仍实际运行。常规通过不代表硬件验收通过。

在可信版本上手动触发[硬件专项](../.github/workflows/hardware.yml)，逐个平台选择带有 ruvis-gpu 和 Windows、Linux 或 macOS 标签的专用自托管运行器。需要交互桌面、Python 和 Bash，x86-64 Linux 还需系统 Vulkan 加载器和 vulkaninfo。保留离屏与窗口两次严格校验的渲染器日志。

[平台工作流](../.github/workflows/platforms.yml) 使用测试浏览器中的配套库。Linux 还在程序旁提供系统 Vulkan 加载器的 `libvulkan.so.1` 和 `libvulkan.so` 链接。独立的 Lavapipe 检查只验证 CPU Vulkan。严格检查拒绝软件设备与回退。Apple 虚拟化设备的结果仅代表该设备。发布应用时另行准备运行库、许可声明和必要的签名。

浏览器基础探针只验证矩形绘制和读回。真实场景、输入、字体和回退见 [WebAssembly 设置示例](web-settings.zh-CN.md)。

[WebAssembly 与浏览器输入](web-settings.zh-CN.md) · [Windows GLES 与 ANGLE D3D11](gles.zh-CN.md) · [未实现与未验证能力](limitations.zh-CN.md)
