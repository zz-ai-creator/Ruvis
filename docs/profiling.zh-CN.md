# 性能分析与基准测试

[文档导航](README.zh-CN.md) · [English](profiling.md)

## 离屏工况

```sh
cargo run --locked --release -p ruvis --features ui --example baseline
```

示例向标准输出写入 CSV。每个进程创建 800 × 600 的场景，缩放为 1。顶部单行输入框高 32 px，下方 568 px 视口包含 100 个固定高 32 px 的按钮。使用软件渲染，无窗口、脚本引擎或系统合成器。

| 阶段 | 计时范围 |
| --- | --- |
| first | 进入 main 后创建场景至首帧渲染完成 |
| rebuild | 同进程重建十次，排除销毁耗时 |
| idle1000 | 300 组，每组 1,000 次无变化渲染调用 |
| scroll | 在 (400, 300) 发送滚轮事件，下行和上行各 83 步，每步 32 px，边界为 2,632 和 0 |
| edit | 每帧追加一个 ASCII 字符，共 100 帧 |
| batch100 | 每帧批量切换全部 100 个文本节点的 Row 和 Item 前缀，共 100 帧 |
| blocked | 渲染线程请求休眠 100 ms |
| recovery | 恢复后提交一个字符并渲染 |

有更新时计时包含更新与软件绘制。单位为微秒，百分位采用最近秩法。独立运行五个进程，各列取五次结果的中位数。单次采样不能估算尾延迟。首帧排除进程加载，可能复用系统缓存。空闲项衡量调用成本，无法代表空闲 CPU 占用。阻塞期间渲染暂停。此基准不测量输入到显示的延迟、内存、GPU 呈现或持续帧率。

## 场景计时与面板诊断

渲染前调用 `scene.set_render_timing(true)`，即可从每次返回的 `Stats` 读取墙钟耗时。默认关闭，关闭时各项时长为零。基准测试使用关闭计时的结果。

| 字段 | 范围 |
| --- | --- |
| `layout_time` | 布局、滚动、弹层与可见节点收集 |
| `text_layout_time` | 布局内的文字叶节点回调和基线计算 |
| `paint_time` | 提交损伤区域到渲染器，不含窗口呈现 |
| `text_paint_time` | 软件绘制内的标签与编辑器内容绘制及合成 |

一次操作包含多次渲染时按字段分别累加。文字耗时已包含在父阶段内。独立测量、浮动绕排预处理和窗口呈现不计入文字子项。测量次数包含缓存命中。

```sh
cargo run --locked --release -p ruvis --features ui --example baseline -- --panels
cargo run --locked --release -p ruvis --features ui --example baseline -- --verify
```

面板测试分别测量纯色填充、直角边框、圆角边框、圆角子项裁剪及带文字的圆角行。每个方向滚动 82 个完整步长及一次 8 px。文字场景另有 100 帧，每帧更新全部 100 个标签。校验使用独立场景、四边独立颜色及整画布重绘，逐像素核对全部 266 帧。计时与校验分开运行。

不透明且边框均匀的面板按扫描线填充覆盖率恒定的中间部分，边缘保留逐像素计算。变换、渐变和独立边色保留通用路径。没有复制上一帧像素。每个场景最多缓存 1,024 份文字数值度量，每个键允许 128 字节文本，字体名与字符串描述符合计最多 512 字节。换行和省略号仍保留宽度约束。字形排版缓冲区独立限制为 32 项。

## 桌面窗口工况

Windows 桌面基准复用软件场景，直接在可见原生窗口中绘制首帧。使用 Rust 构建，可选的矩阵脚本需要 Python 3.10 或更高版本。将配套的 [ANGLE 动态库](gles.zh-CN.md) 放在 Release 可执行文件旁。示例中的变量应替换为当前 DXGI 适配器的十进制 LUID，名称使用可区分适配器的渲染器子串。仅测软件时省略两个 GPU 参数。

```powershell
cargo build --locked --release -p ruvis --features gles --example baseline
$exe = "target/release/examples/baseline.exe"
& $exe --window software
& $exe --window angle $integratedLuid Intel
python tools/desktop_baseline.py $exe target/desktop-results --gpu $integratedLuid Intel --gpu $discreteLuid NVIDIA
```

使用新的输出目录，在空闲桌面上保持窗口可见，避免操作窗口。脚本每次启动新进程，三轮轮换后端顺序，保存程序与动态库哈希。每轮以最近秩法计算 P50 和 P95，再分别取三轮中位数，单位为微秒。每个进程只有一个首帧样本，受系统和驱动缓存影响。

- `run_with_frame_at_scale` 将内容缩放固定为 1，要求逻辑和物理尺寸均为 800 × 600。普通窗口继续跟随显示器 DPI。输入法光标位置和无障碍边界均使用客户区物理像素。
- 每次运行核验 369 次呈现回调，依次为首帧、166 步滚动、一次排队聚焦、100 次单字符提交、100 次整表更新、界面线程休眠 100 ms 后的一次恢复编辑。每步等待上一次呈现完成。滚动与编辑通过帧回调调用场景接口，使用合成操作驱动真实窗口呈现。
- 逐帧检查后端、渲染器身份、D3D11 和回退状态。关闭 GPU 回读。缺少动态库、设备不匹配、回退、运行不完整或额外呈现均使矩阵检查失败。
- `callback_us` 从调度到呈现回调入口，包含无障碍和输入法同步，首帧从构建场景前开始。`interval_us` 为相邻回调入口间隔，恢复帧包含阻塞时间。`present_us` 从桌面绘制入口到呈现或交换返回，包含尺寸同步、帧回调、绘制及同步等待。`queued_us` 仅测聚焦事件从 Wake::input 入队到呈现返回。这些 CPU 墙钟时间无法直接推算 GPU 执行时间、实际显示帧率或输入至屏幕可见的延迟。

## Windows 进程测量

在 Windows 交互桌面中从工作区根目录运行 PowerShell。保持窗口可见，测量期间避免输入。

```powershell
./tools/measure.ps1 -Runs 5
./tools/measure.ps1 -Runs 1 -IdleMs 15000
```

脚本使用锁定依赖构建 Release 示例，每轮依次启动空宿主、设置窗口和离屏滚动三个进程，窗口自动关闭。也可分别运行 `cargo run --locked --release --features desktop --example settings -- --measure`，将参数换成 `--empty` 或 `--scroll`。CPU 和内存由 Windows 脚本采样。

进程 CPU 时间除以实际经过时间，100% 对应一个逻辑核心。记录渲染器、构建配置、缩放、预热、样本数量和分位数算法。校验读回放在计时循环之外。

[损伤、缓存与呈现](rendering.zh-CN.md) · [平台后端与运行检查](platforms.zh-CN.md)
