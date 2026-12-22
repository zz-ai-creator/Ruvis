# Ruvis 原生 Inspector 与框架调试扩展

[English](inspector-native.md) · [实时协议](inspector-live.zh-CN.md) · [深度诊断](inspector-depth.zh-CN.md) · [Inspector 开发工具与性能分析](inspector-analysis.zh-CN.md)

## 架构与实施顺序

|阶段|责任与设计|验收|
|---|---|---|
|P2-1|独立 Rust 进程，Ruvis 软件渲染，官方图标、紫青色与明暗主题|无 Ruvue、Python 或 WebView 运行依赖|
|P2-2|分栏、搜索、树折叠、滚动与属性检查|大树只挂载可见行|
|P2-3|协议 v1 可选 provider，能力发现、修订与卸载|旧端兼容、错误报告原子拒绝|
|P2-4|组件、元素、原生节点按独立 ID 联动|一对多、原窗拾取高亮、过期句柄|
|P2-5|规则、计算值、继承与盒模型|区分宿主样式与原生测量|
|P2-6|组件属性、状态、依赖|仅展示宿主授权提供的数据|
|P2-7|帧、内存、事件分析|显示真实样本、保留空值|
|P2-8|独立构建、自动化与宿主联验|原生应用、框架应用、多窗口与退出|

显式编辑授权与录制见[性能分析指南](inspector-analysis.zh-CN.md)。应用继续拥有逻辑树和源信息，Ruvis 只提供原生句柄和可选的 JSON 扩展。独立工具通过本机授权连接读取数据。业务编辑、脚本执行和远程文件访问不属于调试协议。

## 本地运行

```sh
cargo build --locked --release -p ruvis-inspector
cargo run --locked -p ruvis --features inspector-live --example live_inspector -- --framework
```

另开终端运行 target/release 下的 ruvis-inspector，把示例输出的私有 PORT:TOKEN 粘贴到密码框。示例省略 --framework 即可检查纯原生树。客户端需要 Rust 1.88 或更新版本，Windows CI 会生成独立构建产物。应用默认关闭调试，须同时启用 inspector-live 并调用 Scene::start_inspector 才会监听。

点击 Pick 跟随目标窗口指针，单击树行固定高亮，Clear 清除。拖动分隔线调整宽度，在左右区域分别滚轮浏览。可按名称、ID 或源文件搜索。树上方切换提供方，底栏切换窗口。多个原生节点可通过 Native 轮换。Layout 的盒模型为示意图，尺寸使用逻辑单位，绘制边界使用物理像素，感叹号对应诊断项。Properties 显示属性和 props。Styles、Computed、State 和 Dependencies 按宿主实际提供的字段显示。

## 自动化

```sh
ruvis-inspector --stdin
ruvis-inspector --dump > report.json
ruvis-inspector --open report.json --tree components --panel state --dark
ruvis-inspector --open report.json --tree elements --panel computed --save computed.png
ruvis-inspector --open report.json --page memory --save memory.png
```

用私有管道传送标准输入首行，凭据不得出现在命令参数、日志或报告里。单窗也支持 RUVIS_INSPECTOR，图形界面支持 RUVIS_INSPECTORS 传入最多 16 个不同窗口的别名到凭据的 JSON 映射。同一监听端依次处理连接。--stream 的后续每行发送一条完整请求，例如 {"version":1,"op":"timeline"}，逐行读取回复。--dump 输出含 snapshot、providers、frames 的 UTF-8 JSON。--open 也接受单独的原生快照。--save 把 Inspector 界面渲染为新 PNG，应用截图仍需另行授权。

每个连接使用独立工作线程、仅保留最新结果的信箱和 250 ms 轮询周期。支持增量时按顺序重建节点和绘制表，根据修订号更新框架数据。多次请求可能跨帧。最多保留连接后的 180 帧，性能与内存页各序列按峰值缩放，图上方显示最新值。事件页把记录时段划分成 64 个区间。空闲首连可以没有帧，缺失数据保留未提供状态。长字段在界面可能被截断，完整值可查 JSON。

## 提供方协议

启动后用 Scene::set_inspector_provider(name, Some(report)) 整体替换，传 None 卸载。hello.provider == 1 表示可用，timeline.providerSerial 标记变更，providers 操作返回 revision 和按名称索引的报告。相同报告不递增修订号。先校验再替换，过滤已卸载的原生引用，逻辑行的移除由宿主同步。

```json
{"version":1,"capabilities":["elements","computed"],"components":[],
 "elements":[{"id":"e1","name":"button","parent":null,"nativeNodes":[],
              "computed":{"opacity":1}}]}
```

最多 8 个提供方，每份紧凑 JSON 不超过 8 MiB。名称为 1 至 64 个 ASCII 字母、数字、下划线、点或短横线。能力名不可重复，两个数组必须存在，非空树需要声明对应能力。每行 id、name 为无控制字符的非空字符串，不超过 512 字节。每棵树内 ID 唯一，父行在前，元素可用 component 引用组件 ID。nativeNodes 放置 Scene::inspect_id 的返回值。仅按授权提供 source、attributes、props、styles、inherited、computed、state、dependencies。排除密钥、用户文本和私有路径。客户端不执行代码或打开源码路径。导出文件应按应用数据保护。

运行 cargo test --locked -p ruvis-inspector 和 cargo test --locked -p ruvis --features inspector-live --lib provider。联验覆盖无提供方、节点替换、主题切换、滚动和断开，确认关闭客户端后应用仍可操作。
