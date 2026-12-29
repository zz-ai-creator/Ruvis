# WebAssembly 与浏览器输入

[文档导航](README.zh-CN.md) · [English](web-settings.md)

在仓库根目录构建并启动本地服务。设置了 `CARGO_TARGET_DIR` 时，将服务路径替换为该目录下的 `settings`。

先激活 Emscripten SDK 并确认 `emcc` 在 PATH 中。本轮核验使用 Rust 1.100.1 和 Emscripten 7.0.5。脚本会在构建目录生成链接适配器，匹配 Skia 预编译库的长跳转 ABI。部署时成对保留同一次构建的 `.mjs` 和 `.wasm`。

```sh
rustup target add wasm32-unknown-emscripten
python tools/settings/build.py
python -m http.server 8000 --bind 127.0.0.1 --directory target/settings
```

打开[浏览器演示](http://127.0.0.1:8000/)。Rust 通过 Skia CPU 绘制，宿主在 Canvas 2D 上显示像素。Vulkan 仅用于桌面。

## 试用中文输入

1. 输入本地字体的真实家族名，例如 `Noto Sans CJK SC`，选择对应字体文件，点击 **Restart with font**。重启会重置场景。
2. 打开 **General**，在 **Workspace name** 和 **Notes** 中测试单行与多行输入、拖选、复制粘贴和撤销重做。
3. 使用系统输入法，分别测试候选窗跟随、预编辑、提交和取消。改变缩放比例，滚动页面，输入跨行文字，检查候选窗是否跟随插入点且不遮挡当前行。

透明输入框按画布与视口的实际比例定位。宿主将浏览器 UTF-16 选区转换到 Rust 的 UTF-8 字节位置。历史列表使用十万条虚拟化数据。

## 自动化验证

安装 Playwright 和 Pillow 后运行 `python tools/settings/test.py /path/to/chrome`，还可依次追加字体家族名和文件路径。测试采集浏览器帧，检查滚动、选区与编辑。组合事件和剪贴板事件由测试模拟，系统候选窗仍需单独验证。

[平台后端与运行检查](platforms.zh-CN.md) · [文本编辑与输入法](editor.zh-CN.md)
