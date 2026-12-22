# 实时 Inspector 和统一调试协议

[English](inspector-live.md) · [快照字段](inspector.zh-CN.md)

## 架构和实施顺序

| 阶段 | 实现 | 验收 |
|---|---|---|
| P0-1 | 每个 Scene 显式启用本机监听，独立随机凭据，Wake 回到对应 UI 线程 | 未启用时不监听，拒绝错误凭据，连接可恢复 |
| P0-2 | 独立进程和窗口，调试器退出不影响应用 | 实窗连接、刷新、关闭 |
| P0-3 | 复用 Scene 拾取，软件呈现或 GLES 提交时画高亮 | 物理坐标、移动、释放连接、清除残影 |
| P0-4 | 对照布局树与显示列表，标出隐藏、零尺寸、矩形裁剪和溢出候选 | 分开显示几何与可见像素证据 |
| P0-5 | 记录已提交帧的单调时间及分阶段开销 | 有界历史、帧间隔、FPS、空闲不驱动重绘 |
| P0-6 | 采集软件存储、字形和文字缓存、图像、GPU 资源趋势 | 无数据与零分开，避免叠加重叠计数 |
| P0-7 | 共享已有追踪，显示输入、焦点、主捕获和逐指针捕获 | 不消费宿主记录，不泄露文本，断开恢复 |
| P0-8 | 版本化 JSON 行协议和命令行，支持自动化查询 | 非法请求、过期句柄、协议版本、导出和重连 |

应用线程拥有场景和提交统计。后台线程只负责授权、编解码及等待回复。窗口工具与 CLI 复用同一协议。桌面调试器不依赖宿主框架，Ruvue 的模板位置、组件和 CSS 计算值由宿主按节点 ID 关联。仅使用离线 Inspector 时不引入实时监听。

## 连接和操作

在本仓库打开两个终端，分别运行以下命令。第二个终端需要 Python 3 和 Tk，按提示粘贴第一个终端输出的 PORT:TOKEN。

~~~sh
cargo run --locked -p ruvis --features inspector-live --example live_inspector
python tools/inspector.py
~~~

选择树中节点可在原窗口标出边界与裁剪矩形的交集。Follow pointer 跟随原窗指针，点击仍交给应用。Clear 退出跟随。高亮期间软件路径复制整帧，GLES 在交换前绘制四条边。正式测量性能前应断开调试器。

默认配置和离线 inspector 均不开启监听。桌面应用需要编译 **inspector-live**，并在交给窗口宿主前显式调用 **Scene::start_inspector()**。应用应私下传递凭据，仅示例向标准输出打印。首帧呈现后可连接，每个场景同时接收一个客户端。启动后及图像缓存变化后调用 **set_inspector_images(Some(&cache))** 更新字节数。断开后清除高亮与实时历史，恢复原有计时设置。凭据可重连，直至场景销毁或调用 **stop_inspector()** 撤销。返回 true 时宿主需请求重绘。

## 自动化与字段

使用 **python tools/inspector.py snapshot > frame.json** 导出快照。还可使用 **pick 60 120**、**timeline** 或 **stream**。凭据从 RUVIS_INSPECTOR 或标准输入首行读取，不放进命令参数和共享日志。stream 自动完成握手，每行一条请求。查看历史时保持连接。

~~~jsonl
{"version":1,"op":"snapshot"}
{"version":1,"op":"pick","x":60,"y":120}
{"version":1,"op":"highlight","node":"1:4294967300"}
{"version":1,"op":"follow"}
{"version":1,"op":"timeline"}
{"version":1,"op":"clear"}
~~~

直接连接 127.0.0.1 的 PORT，先发送 **{"version":1,"op":"hello","token":"TOKEN"}** 获取操作清单。响应包含 version 1 和 result 或 error。UTF-8 请求连同 LF 最多 4096 字节。格式错误或单行读取超时 8 秒会断开连接。本机明文协议，凭据和报告均需保护。不支持远程执行或修改业务数据。导出像素需要[宿主单独授权](inspector-depth.zh-CN.md)。

- pick 使用客户区物理像素，返回字符串 ID 或 null。highlight 需替换成实际返回的 ID。过期或无绘制记录返回 notDrawn。快照或拾取返回 pending 时等呈现后再试。
- snapshot 在离线报告上增加 selection、serial、diagnostics 和最多 256 条 liveEvents。seq 缺口表示记录被淘汰。宿主记录独立保留。capture 和 pointerCapture 可以显示同帧内的捕获变化。省略文本、密码、剪贴板内容和标签。坐标和角色仍可能暴露操作习惯。
- hidden、zeroSize、noDraw、clipped 和 overflowCandidate 标记几何现象。需人工区分有意溢出、兄弟遮挡与逐像素遮罩。整树快照成本随挂载量增加。
- timeline 包含连接后最近 180 次呈现、serial、eventSerial 和 nowUs。事件与帧的 us 使用同一单调时钟。布局、绘制、呈现、交换均用微秒，FPS 按最近呈现间隔估算。空闲时新连接可能没有帧，查询不驱动重绘。各类条目与字节数可能重叠，GPU 驻留量为估算，未提供的数据为 null。

## 回归

执行 **python tools/verify.py L3**。构建示例后，在可见 Windows 桌面运行 **python tools/test_live_inspector.py 示例程序路径**。另以 **inspector-live,gles** 构建，将 ANGLE 两个 DLL 放在程序旁，在路径后加 **--gles** 复测。探针移动并恢复光标，核对原窗像素、焦点和捕获、重连及子进程关闭。浏览器沿用[离线查看器](inspector.zh-CN.md)。
