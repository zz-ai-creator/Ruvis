# Inspector 深度诊断与自动化

[English](inspector-depth.md) · [连接和基础协议](inspector-live.zh-CN.md)

## 架构和实施顺序

|阶段|实现边界|验收条件|
|---|---|---|
|P1-1 增量|连接持有节点、绘制顺序基线，按修订号发送差量|增删改、重排、过期重置、断线隔离|
|P1-2 源码|宿主显式登记逻辑源文件、组件、行列，与场景句柄双向关联|同一来源多节点、销毁清理、拒绝绝对路径|
|P1-3 布局|结合可见性、裁剪、交互和绘制顺序报告风险|有证据的遮挡候选、隐藏与离屏分开|
|P1-4 重绘|按提交帧关联写入事件、测量计数、损伤与 GPU 上传|区分触发与实际工作，保留无法归因的部分|
|P1-5 性能|帧阶段火焰图、预算、分位数和慢帧|嵌套阶段不重复累加，明确单位|
|P1-6 资源|节点生命周期、测量缓存命中与淘汰、驻留增长|将可疑增长与已证实泄漏分开|
|P1-7 图像|宿主另行授权单帧截图和节点裁区，保留物理像素与比例|软件与 Skia Vulkan 原图、禁用拒绝、跨 DPI 独立基线|
|P1-8 自动化|结构化查询、报告、断言、独立多窗口连接|失败返回非零，不执行任意代码，不记录凭据|

场景线程在提交边界采样，连接线程负责差量传输，客户端计算统计并呈现。沿用 inspector-live 的显式启用机制，保持原协议和离线工具兼容。

## 启用与接入

默认构建、离线 inspector 和只编译未启动的 inspector-live 都没有调试监听。使用 [实时 Inspector](inspector-live.zh-CN.md) 的凭据和窗口。Rust 能力 inspector-depth 为 1，hello 返回 depth 1，协议仍为 v1。此前的客户端可继续读取 snapshot。每个场景有独立凭据，凭据不得写进日志。

~~~rust,ignore
let private_endpoint = scene.start_inspector()?;
scene.set_inspector_source(button, Some(("views/Settings.rv", "Save", 42, 9)))?;
// 仅在允许导出整个窗口内容的独立调试环境中执行
scene.set_inspector_capture(true)?;
~~~

file 是相对逻辑标识，行列从 1 开始。不得传入敏感文件名或文本。复用节点时宿主更新映射，传 None 解绑，销毁自动清理。应用应以窗口名和节点 ID 的组合作为键。宿主负责解释模板与 CSS，协议不会打开源文件。

## 查询与差量

在 tools/inspector.py stream 连接中逐行发送以下请求。用真实 revision 替换示例数字。

~~~jsonl
{"version":1,"op":"locate","file":"views/Settings.rv","line":42}
{"version":1,"op":"delta"}
{"version":1,"op":"delta","since":1}
{"version":1,"op":"timeline","after":12}
~~~

locate 按 file、component、line、column 精确交集返回所有对应节点。反向查看 nodes 中的 source。delta 的 nodes 和 draw 各自提供 put、remove 和按需返回的 order，其余字段在 state。首次、重连或修订号不匹配会返回 reset，清空本地表再应用。每个连接只保留上一次差量基线。变化后的场景仍需在 UI 线程生成完整报告，snapshotUs 计此耗时，不含传输。窗口按帧、事件、元数据序号变化读取，时间线按 after 增量拉取，最多保留最近 180 帧，检查 serial 是否断档。

布局检查沿用矩形几何。transparentControl 指自身透明的交互控件。coveredCandidate 给出覆盖者和相交矩形，只检查后绘制的至多 64 个实色矩形面板中的同级节点。圆角、遮罩、祖先透明和有意溢出仍需结合截图判断。不能据此认定交互不可达。

## 诊断与自动化

~~~sh
python tools/inspector.py query --where '{"issue":"clipped"}'
python tools/inspector.py assert --where '{"component":"Button"}' --count 1
python tools/inspector.py report --seconds 3 --budget 16667
python tools/inspector.py capture --output "base-{scale}.png"
python tools/inspector.py capture --reference "base-{scale}.png"
~~~

- query 支持 id、kind、role、visible、disabled、pointer、parent、component、file、line、issue、focused、drawn，条件同时成立。assert 数量不符和截图不一致返回 1。sessions 从私有环境变量 RUVIS_INSPECTORS 读取窗口别名到凭据的 JSON 对象，每行请求另加 window 字段。各窗口独立维护连接，在 8 秒内逐窗发送请求，超时后重连。
- report 采样 0 至 6 秒。空闲不产生帧。present 是桌面绘制入口到提交返回的微秒时长，含布局、绘制和交换，非屏幕显示延迟。Slowest 页展示最慢帧阶段火焰图，横向按耗时排列，嵌套条带为子集，非 CPU 调用栈采样。按最近秩给出分位数。预算只用于报告。截图帧标记 capture，应从性能对比中分离。
- causes 给出两次呈现间的写入和失效事件、损伤、测量与主视觉提交的上传字节。每帧最多 32 条相关事件、128 个工作节点，事件历史最多 256 条。incomplete 表示可能截断。共享缓存、特效以及窗口系统重绘可能无法归属单个节点。重复事件提供排查线索，不能直接认定因果。
- 命中率按文字度量命中除以命中与未命中之和计算，另报跳过及淘汰。lifecycle 为累计挂载和销毁，报告计算首尾差。至少 8 帧连续有值、无下降且至少 4 个不同值时标记 sustainedGrowth。缓存预热也可能触发，需重复进入和离开页面检查。各字节指标有重叠，不能相加当作进程内存。

## 截图边界与验证

示例加 --capture 显式授权。capture 可附 node，触发整窗重绘，pixels 在成功提交后一次性返回 rect、scale、serial、node 与十六进制 RGB。pending 时重试。取图在高亮前，裁区是节点边界与裁剪交集，可含其他覆盖物，不含系统弹窗。Skia Vulkan 每次请求同步读回整帧，裁区不能减少读回成本。超过 16777216 像素或含密码编辑器时拒绝。授权可用 set_inspector_capture(false) 撤销，断开清除待取图。其他可见敏感内容无法自动识别，只授权可信环境。

CLI 图像功能需要 Pillow，输出文件必须不存在。{scale} 按实际内容比例展开，逐档原尺寸 RGB 严格比较，报告差异像素、范围和各通道峰值。Windows 运行 tools/test_live_inspector.py 和 tools/test_inspector_depth.py，参数为示例可执行文件，硬件构建另加 --skia-gpu。前者分别不加和加 --capture，后者启动三个独立进程，以 1、1.25、2 倍固定内容比例验证各自基线和单像素失败。该验证不覆盖真实跨屏移动。
