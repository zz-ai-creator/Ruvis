# 平台后端与运行检查

[文档导航](README.zh-CN.md) · [English](platforms.md)

默认构建只包含几何核心。`desktop` 提供软件窗口。`gles` 在桌面运行时加载 ANGLE，应用通过 `Scene::prefer_angle(true)` 选择。查看实际呈现帧的 `Stats::gpu_renderer` 和 `gpu_fallback`。

| 平台 | 可选后端 | 配套库与条件 |
| --- | --- | --- |
| Windows | ANGLE D3D11 | `libEGL.dll` 和 `libGLESv2.dll`，支持 HWND 和离屏 |
| Linux | ANGLE Vulkan | `libEGL.so` 和 `libGLESv2.so`，需要 Vulkan 加载器、驱动和 X11。暂不支持原生 Wayland 表面 |
| macOS | ANGLE Metal | `libEGL.dylib` 和 `libGLESv2.dylib`，窗口需要主线程上的 AppKit 图层 |
| 浏览器 | WebGL2 | 由浏览器决定图形实现，可能使用软件设备 |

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

[平台工作流](../.github/workflows/platforms.yml) 使用测试浏览器中的配套库。Linux 还在程序旁提供系统 Vulkan 加载器的 `libvulkan.so.1` 和 `libvulkan.so` 链接。独立的 Lavapipe 检查只验证 CPU Vulkan。严格检查拒绝软件设备与回退。Apple 虚拟化设备的结果仅代表该设备。发布应用时另行准备运行库、许可声明和必要的签名。

浏览器基础探针只验证矩形绘制和读回。真实场景、输入、字体和回退见 [WebAssembly 设置示例](web-settings.zh-CN.md)。

[WebAssembly 与浏览器输入](web-settings.zh-CN.md) · [Windows GLES 与 ANGLE D3D11](gles.zh-CN.md) · [未实现与未验证能力](limitations.zh-CN.md)
