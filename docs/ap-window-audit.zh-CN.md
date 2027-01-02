# AP0 原生窗口能力审计

基于 2d6b4f7。仅为 standard-api 设计记录，不增加公共接口。源码位置相对 crates/ruvis/src。

|证据|原有行为|上层约束|
|---|---|---|
|desktop/windows.rs WindowSpec、run_windows_with_events|主线程共用事件循环，独立 Scene 和回调。owner 必须排在子窗口前，modal 需要 owner|每个原生客户持有自己的生命周期，不以数组下标充当可跨会话句柄|
|desktop.rs Wake|open_window 以工厂创建客户端，update 接收 Send 闭包，request_redraw 按窗口请求重绘|投递结果不能证明窗口创建或显示完成。不能在 UI 线程等待工作线程互调|
|desktop/windows.rs WindowCommand::apply|Title、Visible、Focus、Minimize、Maximize、Fullscreen、Resizable、Decorations、Drag|全屏为当前屏无边框。Focus 无对称 blur。透明软件缓冲仍为 RGB|
|同上 Monitor、Limits，desktop.rs resize|指定显示器的逻辑偏移换算外框物理原点，约束和调整的是逻辑客户区|不能拼成完整的 Electron 外框或内容矩形。后续若需要，补原生内外框观测和移动，先验证平台|
|desktop/windows/events.rs WindowState、MonitorInfo|客户区物理尺寸、可选外框物理位置、scale、临时显示器序号。可见性、最小化等可缺失|多屏负坐标须按各屏原点换算。无稳定 Display id、工作区和完整屏幕事件承诺|
|同上 DesktopEvent、CloseDecision|Opened、Changed、Snapshot、CloseRequested、Closed。Allow、Cancel、Defer 配合 resolve_close|关闭请求按序号裁决，销毁后停止投递。Closed 在所属子窗口及表面租约释放后通知|

联编证据位于 Ruvue standard-api 的 tools/ap-probe。双窗口共用循环，分别呈现不同根内容和接收消息。实测只覆盖 Windows 默认后端。父子模态、关闭取消、跨屏与 DPI、GPU、其他平台需要在正式实现后独立验收。无需在 Ruvis 引入 Electron、模板、Signal 或额外 DOM。
