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

## 创建桌面计数器

在新的 Rust 二进制项目中添加 Ruvis，用下方代码替换 `src/main.rs`。运行 `cargo run`，点击计数器，或按 Tab 聚焦后按 Enter。

```sh
cargo add ruvis@0.1.0 --features desktop
```

```rust
use ruvis::desktop;
use ruvis::ui::{Change, Ink, Role, Scene, Visual};

fn main() -> Result<(), String> {
    let mut scene = Scene::new(320, 120, 1.0).unwrap();
    let label = |n| Visual::Text(format!("Clicks: {n}"), 24.0, 600, Ink::Accent);
    let button = scene.append(scene.root(), Default::default(), label(0)).unwrap();
    scene.control(button, "Increment counter", Role::Button).unwrap();

    let mut count = 0;
    desktop::run_interactive(
        "Counter",
        scene,
        move |scene, target| {
            if target == button {
                count += 1;
                scene.apply(vec![Change::Visual(button, label(count))]).unwrap();
            }
        },
        |_, _, _| {},
    )
}
```

## 选择 Cargo 特性

| 特性 | 能力 |
| --- | --- |
| 默认 | 无依赖、无堆分配的 `no_std` 像素几何与损伤跟踪 |
| `ui` | 保留场景、Taffy 布局、Parley 文字、编辑、图像及离屏软件渲染 |
| `desktop` | 原生窗口、输入、剪贴板和无障碍，默认软件渲染 |
| `gles` | 桌面按场景选择 ANGLE 加速 |
| `webgl2` | WebAssembly 宿主可选的 WebGL2 绘制 |
| `authoring` | [文档编辑、图形组、路径运算、颜色与导出](docs/authoring.zh-CN.md) |
| `media` | 动画 GIF、APNG、WebP 与静态 AVIF 解码 |
| `texture` / `texture-d3d11` | 共享帧协议及 Windows D3D11 纹理导入 |

Windows、Linux、macOS 可使用桌面软件渲染。可选的 ANGLE 后端分别使用 D3D11、Vulkan 和 Metal，其中 Linux X11 和 macOS 仍为实验性支持。ANGLE 需单独部署。浏览器使用 Canvas 2D 或 WebGL2，实际加速方式由浏览器决定。

参见[贡献指南](CONTRIBUTING.md)和[文档导航](docs/README.zh-CN.md)。
