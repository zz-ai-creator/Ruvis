# 示例截图与实测数据

[English](showcase.md) · [项目首页](../README.zh-CN.md) · [性能分析](profiling.zh-CN.md)

在仓库根目录运行，使用 Python 3.10 或更新版本和本机稳定版 Rust 工具链。[生成脚本](../tools/showcase.py)仅使用 Python 标准库。输出位于 Cargo 的目标目录下，脚本会打印路径，不会覆盖仓库中的图片。

```sh
python tools/showcase.py
```

[设置示例](../crates/ruvis/examples/settings.rs)通过 `--snapshot` 渲染初始外观页。[展示示例](../crates/ruvis/examples/gallery.rs)渲染其余五张图。六张图都使用软件渲染，尺寸为 880 × 566。系统字体可能影响字形与折行。

| 图片 | 示例入口 | 绘制路径 |
| --- | --- | --- |
| [设置](../assets/showcase/settings.png) | `settings` | Scene 布局、文字、SVG 和控件 |
| [表格](../assets/showcase/grid.png) | `ledger` | Scene 虚拟表格、生成数据和矩形选区 |
| [画布](../assets/showcase/canvas.png) | `waves` | Canvas2D 使用两种渐变画笔描边 |
| [绘图](../assets/showcase/drawing.png) | `stack` | GroupDrawing 导出图形，叠加到带文字标注的 Canvas2D 网格 |
| [文档](../assets/showcase/document.png) | `document` | 用 Canvas2D 绘制 Document 字形轮廓和内联对象 |
| [笔迹](../assets/showcase/pen.png) | `studio` | 路径并集、交集、差集与模拟数位笔采样 |

需要体验交互导航和选区时，可分别运行两个桌面示例。

```sh
cargo run --locked -p ruvis --features desktop --example grid
cargo run --locked -p ruvis --features desktop --example drawing
```

## 测量方法

测试采用 Ruvis [497f1b5](https://github.com/zz-ai-creator/Ruvis/tree/497f1b5)、Windows x64、Intel Core i7-11800H、Rust 1.100.1、Release 构建和软件渲染。硬件、系统负载和字体都会影响耗时。展示图与性能测试使用不同场景。

```sh
python tools/showcase.py --measure
```

脚本将各工况运行五轮，以微秒保存[逐轮数据](benchmarks/software.csv)。分别对五个 P50 和五个 P95 取中位数。计时包含更新和离屏渲染，不含文件编码、显示同步和窗口呈现。

| CSV 工况 | 单次测量内容 | P50 毫秒 | P95 毫秒 |
| --- | --- | ---: | ---: |
| first | 每进程构建并首次绘制 800 × 600 场景一次 | 12.9663 | — |
| scroll | 滚动 100 行基准列表 | 0.1876 | 0.2454 |
| edit | 追加一个字符并重绘 | 1.0180 | 1.7817 |
| batch100 | 修改 100 个文字节点 | 0.5434 | 0.6380 |
| history | 十万条事件复用七个槽位，每次滚动 32 px | 0.3151 | 0.3618 |
| 1920-0 | 在 100 万行 × 100 列的表格中双轴滚动 | 3.2230 | 5.3670 |
| 1920-1 | 轮转十万个采样点，每个分桶取最大值绘制曲线 | 6.7270 | 9.0470 |
| 1920-2 | 在一万个图形中移动一个标记，执行命中测试并更新相机 | 0.0830 | 10.6620 |
| 1920-3 | 软件后端执行 Canvas2D 录制指令 | 0.0780 | 0.0940 |
| 1920-4 | 修改 512 个带阴影面板中的 16 个 | 1.0260 | 1.6350 |
| 1920-5 | 位图画布，1920 × 1080 | 3.4550 | 5.3710 |
| 3840-5 | 位图画布，3840 × 2160 | 14.4420 | 18.6500 |

[基础示例](../crates/ruvis/examples/baseline.rs)遵循[离屏测量协议](profiling.zh-CN.md)。[设置页滚动](../crates/ruvis/examples/settings/measure.rs)预热 20 帧后测量 300 帧。[绘制压力测试](../crates/ruvis/examples/paint_stress.rs)每项预热 4 帧后测量 60 帧。相机每 8 帧平移、每 16 帧缩放，中位数无法反映较慢的视图变化。两条画布路径每次填充一个 128 × 64 的半透明矩形，每 32 帧重置一次。4K 工况反映大画布局部修改的成本。

### 桌面设置窗口

在可交互的 Windows 桌面运行以下命令。脚本会自动打开和关闭窗口。

```powershell
pwsh -File tools/measure.ps1 -Runs 5 -IdleMs 2500
```

[Windows 测量脚本](../tools/measure.ps1)交替打开空窗口和设置窗口。[设置窗口记录](benchmarks/settings.csv)仅包含带内容的窗口，物理尺寸为 1100 × 708。从进入 `main` 到首次呈现回调的中位数为 **71.68 ms**，范围为 67.15 至 122.49 ms，不含进程加载时间。窗口稳定 300 ms 后空闲 2.5 秒，工作集中位数为 **26.8 MiB**，私有字节中位数为 **11.9 MiB**。这两项为进程级采样，不代表峰值或单个控件的内存开销。
