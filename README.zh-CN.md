<p align="center"><img src="assets/branding/icon.svg" width="96" height="96" alt="Ruvis"></p>

# Ruvis

[crates.io](https://crates.io/crates/ruvis) · [API](https://docs.rs/ruvis/latest/ruvis/)

**面向 Rust 应用和 UI 框架的保留模式 UI 引擎。**

应用创建场景后，可以单独更新节点。Ruvis 负责布局、文字、输入、无障碍和绘制，并根据变化区域局部重绘。可以直接使用 Rust，也可以通过[场景接口](docs/integration.zh-CN.md)接入框架。

[English](README.md) · [文档导航](docs/README.zh-CN.md) · [平台支持](docs/platforms.zh-CN.md) · [第一个场景](docs/start.zh-CN.md) · [能力边界](docs/limitations.zh-CN.md) · [MIT 许可](LICENSE)

## 运行设置示例

从仓库源码构建 UI 示例，建议使用 Rust 1.96 或更新的稳定版，并安装系统字体。Linux 桌面还需要窗口系统和 Fontconfig。

```sh
git clone https://github.com/zz-ai-creator/Ruvis.git
cd Ruvis
cargo run --locked -p ruvis --features desktop --example settings
```

打开 **General** 编辑工作区名称，进入 **Notifications** 滚动浏览十万条模拟事件。配置仅保存在内存中，关闭窗口后清空。浏览器版见 [WebAssembly 设置示例](docs/web-settings.zh-CN.md)。无窗口运行可使用 `cargo run --locked -p ruvis --features ui --example trace`。

使用 `--snapshot` 生成无窗口截图。有关桌面窗口自动验证的步骤，见[贡献指南](CONTRIBUTING.md)。

## 选择 Cargo 特性

| 特性 | 能力 |
| --- | --- |
| 默认 | 无依赖、无堆分配的 `no_std` 像素几何与损伤跟踪 |
| `ui` | 保留场景、Taffy 布局、Parley 文字、编辑、图像及离屏软件渲染 |
| `desktop` | 原生窗口、输入、剪贴板和无障碍，默认软件渲染 |
| `gles` | 桌面按场景选择 ANGLE 加速 |
| `webgl2` | WebAssembly 宿主可选的 WebGL2 绘制 |
| `texture` / `texture-d3d11` | 共享帧协议及 Windows D3D11 纹理导入 |

Windows、Linux、macOS 可使用桌面软件渲染。可选的 ANGLE 后端分别使用 D3D11、Vulkan 和 Metal，其中 Linux X11 和 macOS 仍为实验性支持。ANGLE 需单独部署。浏览器使用 Canvas 2D 或 WebGL2，实际加速方式由浏览器决定。

## 局部重绘

移动元素时，将旧位置和新位置都标记为失效。`Damage::take` 返回覆盖变化范围的矩形并清空记录。矩形以左上角为原点，单位为物理像素，右边界与下边界不计入。尺寸变化后重建跟踪器并使整个画布失效。[Rust 示例](README.md#track-a-moving-element)展示了这一过程。

参见[贡献指南](CONTRIBUTING.md)和[文档导航](docs/README.zh-CN.md)。
