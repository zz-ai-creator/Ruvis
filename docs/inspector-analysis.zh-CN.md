# Inspector P3 开发体验与性能分析

[English](inspector-analysis.md) · [原生客户端](inspector-native.zh-CN.md)

## 架构与实施顺序

|目标|实施|验证|
|---|---|---|
|P3-1|本地工作区、快捷键、上下文菜单、复制和分栏|保存后重开，排除凭据|
|P3-2|指针跟随、锁定、上下级和双节点几何测量|缩放、空盒、节点失效|
|P3-3|显式授权临时样式，按会话撤销|拒绝、撤销、外部覆盖、断开|
|P3-4|客户端合成损伤、裁剪、溢出与效果标记，按需预览|未授权无读回，标明数据来源|
|P3-5|时间范围、阶段瀑布图、分位数和慢帧|缺失与零值分离|
|P3-6|资源基线、缓存、增长和保留对象|跨窗口隔离，不推断泄漏|
|P3-7|提供方报告更新原因、样式来源与依赖|Ruvue 实测，源码根目录显式授权|
|P3-8|有界录制、离线回放、结构化比较与异常输出|同样本回放、基线对比与 Explorer 联验|

应用只发布原生事实，框架提供逻辑元数据，客户端独立聚合分析。监听、像素读取、临时修改各有独立开关。保留原性能门禁。

## 使用

示例和客户端分别启动。使用私有管道输入首行凭据，同一窗口一次只接一个客户端。命令中的节点 ID 应替换为报告里的实际值。

```sh
cargo build --locked --release -p ruvis-inspector
cargo run --locked -p ruvis --features inspector-live --example live_inspector -- --framework --edits --capture
```

```sh
ruvis-inspector --stdin --workspace desk.json
ruvis-inspector --record run.rvt --samples 40
ruvis-inspector --open run.rvt --sample 5 --page performance --save frame.png
ruvis-inspector --open run.rvt --analyze --budget-us 16667 --baseline before.json
ruvis-inspector --open report.json --tree elements --node button1 --panel source --source-root ./src
```

右键树行或点击菜单。Ctrl+C 复制选中行 JSON。Ctrl+S 保存分栏宽度、主题、页面、树和面板到指定工作区。快捷键避开搜索编辑器。F2 跟随目标窗口指针，Inspector 内按 Enter 锁定，Esc 清除，上下键定位父节点和首个子节点。用 Pin 固定参照，再在 Measure 中查看物理边界、逻辑尺寸和间距。计算基于绘制包围盒，缺失几何保留未提供状态。

## 临时样式

仅可信调试宿主在启动后调用 Scene::set_inspector_edits(true)。hello.edits 控制 Edit 页，界面提供常用值。精确数值可通过 --stream 在凭据行后发送。

```json
{"version":1,"op":"override","node":"1:4294967300","property":"padding","value":8}
{"version":1,"op":"undo"}
{"version":1,"op":"restore"}
```

逻辑宽高范围 0–8192，统一内边距 0–512，透明度 0–1，面板或文字颜色使用 0–16777215 的 RGB 整数。会话通过原生布局和绘制接口临时写入，最多保留 128 次变更，会影响布局、观察器和绘制，不回写源码。编辑器、受管图片几何、外部表面基底和运动轨道占用的节点不接受修改。Undo 或 Ctrl+Z 撤销一次，Restore、断连和撤权按逆序恢复仍匹配预览值的字段。应用随后写入不同值时保留应用值，同值写入无法区分。卸载时丢弃记录，新运动在取底值前释放预览。

## 渲染与分析口径

Render 在客户端闪示采样到的损伤。Clip 对比选中节点边界与裁剪，Overflow 包括被裁剪的候选，Effects 显示效果或光栅缓存节点。GPU layers 显示最近一次记录的桌面 GLES 帧中最多 128 个隔离区域，详见 isolations 和 causes.incomplete，不可据此还原驱动内部的合成树。区域图最多绘制 500 项。Capture once 另需宿主授权，只读取一次客户区图像，静态预览可能过时。常规轮询不读取应用像素。敏感操作前应断开调试。

Performance 可查看全部保留帧或最近 30、60、120 帧。点击堆叠条定位帧，默认选耗时最长的有效帧。呈现时间已包含布局与绘制，余段为其他开销，嵌套子阶段不重复累加。JSON 使用微秒，分位数使用最近秩。界面按 16667 微秒标记慢帧，命令行预算仅用于生成报告。Memory 可固定基准，比较资源变化并列出前 128 个保留 ID。仅同一场景生命周期内可按 ID 判断保留关系，不能直接推断泄漏。

提供方可附加含 reason、fields、sequence 的 updates，以及 dependencies、styles 和含 file、line、column 的 source。投影变化仅代表宿主实际观测到的更新。Source 只在显式授权且规范化的本地根目录内读取最大 2 MiB 的 UTF-8 文件，按从 1 开始的行号定位，不执行编辑器命令或提供方代码。

录制首行是 RUVIS-TRACE/1，随后每行是一份含 elapsedMs 的完整 UTF-8 JSON 报告。采样间隔为 250 毫秒加请求耗时，最多 600 次或 256 MiB，必须指定新文件。--sample 从 0 开始，默认最后一份，单份最多包含最近 180 帧。回放仅重建观测状态，不向应用重新注入输入。报告按应用数据保护。--analyze 输出计时、慢帧原因、资源增长、缓存命中比例、诊断和可选基线对比。对照须保持负载和后端一致。

Windows 下向 tools/test_native_inspector.py 传入客户端与示例路径。示例启用 ANGLE 并备好 DLL 后可追加 --gles。脚本检查授权、撤销、断开、截图、录制和离线视图。Python 仅用于外部测试。
