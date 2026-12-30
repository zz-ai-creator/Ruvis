# 输入设备、选区与数据传递

[文档目录](README.zh-CN.md) · [English](devices.md)

Scene 保存焦点、指针捕获、快捷键、选区和拖放会话。宿主转换平台事件，提供单调时钟并呈现画面。应用决定提供哪些数据、是否接收以及如何更新模型。节点句柄只在所属场景有效，跨窗口传递使用独立的数据对象。

## 接入顺序

1. 启用 `ui`，注册监听器，完成首帧布局，后续事件复用同一场景。
2. 按下文的单位传入按键、指针和滚轮事件。仅对未消费的按键执行平台默认行为。回调产生的数据修改可以先放入队列。
3. 注册可选文字、拖动源和接收区域，在下一帧前应用队列中的修改。避免在拖动预览和主动播报中放入隐私数据。
4. 按 `deadline()` 安排唤醒，调用 `tick(now)` 后重绘受影响区域。捕获丢失时取消手势，窗口失焦时派发 `Input::Blur`。
5. 通过宿主无障碍适配器暴露文本范围和虚拟数据。分别验证交接、取消、焦点、Unicode 边界和渲染结果。

## 键盘、指针与光标

`route_physical_key(&event, Some("KeyQ"))` 同时传递物理键位和逻辑字符。只提供逻辑键时使用 `route_key`。通过 `on_shortcut` 在需要的作用域注册快捷键。同一节点先调用按键监听器，再检查快捷键，随后沿祖先链向上直到模态边界。Control、Alt、Shift 和 Meta 需要完全匹配。禁用重复触发的快捷键会消费重复按下事件，释放事件仍提供给监听器。输入法预编辑期间优先交给输入法。

`dispatch_contact` 接收独立触点编号、客户区物理坐标、归一化压力和可选的两轴倾角，倾角单位为度。最近的 `on_contact` 祖先持有捕获，直到结束或取消。未被接管的首个触点沿用主指针点击路径。同一触点应避免再次派发合成鼠标事件。桌面宿主接入触摸和平台已报告的压力，鼠标监听器接收主键拖动。具备原生笔接口的宿主可直接提交 Pen 和倾角。当前桌面事件库无法在所有平台稳定提供笔类型和倾角。

`wheel_pixels` 只对物理位移除一次缩放系数。`wheel_xy` 使用可包含小数的逻辑位移，正值向右和向下。`set_cursor` 沿祖先继承，拖动期间按照捕获目标或拖动源解析。自定义光标使用直通 Alpha 的 RGBA8，热点必须位于图内，每边最多 256 像素。系统可能有更低的限制。

## 剪贴板与拖放

`Transfer` 支持文字、RGBA8、文件路径和具名私有字节流。接收外部数据后应在解码或打开文件前检查格式和应用限额。`MemoryClipboard` 保留一个值。使用 `desktop` 时，在持有剪贴板期间保持 `SystemClipboard::open()` 返回的对象存活。通过 `Clipboard` 读写，标准格式标识为 `text/plain`、`image/rgba8` 和 `application/x-file-list`。Windows 私有格式注册名为 `Ruvis.Transfer.1/<name>`，数据前附小端 u64 字节数。其他桌面平台对私有格式返回错误。嵌入宿主可以实现自有适配器。

Windows 通过 `clipboard-win` 处理原生文本、UTF-16 文件列表和私有数据。文本和文件列表的原生存储上限各为 16 MiB，写入前拒绝含有 NUL 的文本。私有数据连同长度头最多为 64 MiB。读取时在同一次加锁期间检查分配长度并复制数据，返回前校验 `Transfer`。

启用 `clipboard-image` 后，Skia 将非预乘 RGBA8 编码为 PNG，适配器同时发布自底向上的 `CF_DIBV5`。读取时依次选择 PNG、`CF_DIBV5`、`CF_DIB`，首个可用格式解码失败即报错。每张图片的编码数据上限为 256 MiB，像素上限为 3,200 万。此路径独立于公开的 `png` 特性。其他桌面平台通过 `arboard` 的 `image-data` 功能传输图片。

主指针按下时记录最近的 `set_drag_source`。任一轴移动达到四个逻辑像素后开始拖动并取消点击。`DragOffer::new` 接受可选预览图。桌面宿主将尺寸符合限制的预览用作光标。Enter 和 Over 回调返回是否接收，释放前重新命中并检查，只有接受时才提交 Drop。拒绝或取消时向原目标发送 Leave。Escape 优先取消拖动，删除拖动源或窗口失焦也会终止会话。

自定义宿主可以克隆 `drag_offer()`，跨出原窗口时调用 `drag_leave`，将目标窗口的客户区坐标传给 `drag_over` 和 `drop_offer`，最后在源场景调用 `cancel_drag`。`run_windows` 根据客户区原点和物理尺寸转换鼠标捕获坐标，跳过被模态窗口阻挡的窗口。只有几何信息可用时，重叠窗口按注册顺序逆序查找。无法获得全局原点的平台需要目标窗口提供移动事件。接收系统文件需要已知的客户区指针位置。该协议不提供向其他进程发起系统拖放的能力。

## 文字、自动滚动与无障碍

文档宿主可启用 `document-text` 修订 1。调用 `set_document_text`，
元素文字传 `Some(DocumentText::Element)`，弹性容器直接包含的文字传
`Some(DocumentText::Anonymous)`，后者从行内空白起拖时使用行首。
`Control` 标签可以被跨越的选区包含，自身不能发起拖选。
派发可取消的选择事件前可用 `document_selection_target` 查询默认目标。
传 `None` 关闭该叶节点的选择。拖动经过空白时，选区延伸至最近的可见文档文字。
范围沿用场景显示顺序，完全裁掉的叶节点不参与。

普通文字叶节点通过 `set_selectable` 启用选择。双击选中 Unicode 分词片段，三击选择排版行。`select_text` 接收两组句柄及 UTF-8 字节偏移，端点必须位于字素边界，允许反向拖选。`selected_text(separator)` 按显示顺序连接参与的文字。回收或删除的节点不能充当持久记录标识。选区使用排版簇和软件、GPU 共用的透明缓存图层。编辑器独立使用 `set_editor_selection` 和 `selection_offsets`。

表格拖选、文字拖选和拖放接收区使用最近的滚动视口。边缘区域最多 24 个逻辑像素，各轴速度上限为每秒 960 个逻辑像素。时钟以 16 ms 为步长请求唤醒，单步时间上限为 100 ms。释放、取消或到达滚动尽头时停止。宿主也可以主动调用 `auto_scroll`。

`accessible_grid_cell` 通过数据提供器查询屏外地址或合并区域，无需挂载或滚动。桌面无障碍树提供已挂载单元格和滚动动作。编辑器 TextRun 将字素索引转换成 UTF-8 字节位置，支持 SetTextSelection。密码和预编辑状态不提供此文字子树。场景可查询[字素矩形并按视觉行移动](application.zh-CN.md)。桌面折行文本运行仍使用字段边界。`announce` 发布带序号的普通或紧急播报，同帧多次更新可能合并。

## 验证

```sh
cargo test --locked -p ruvis --features ui --test devices
cargo run --locked -p ruvis --features desktop --example transfer -- --smoke
cargo run --locked -p ruvis --features desktop --example transfer
```

[双窗口示例](../crates/ruvis/examples/transfer.rs) 接收文本和文件。冒烟模式在每个窗口内独立执行拖放。Windows 交互桌面可用 `python tools/transfer_windows.py <transfer.exe路径>` 在两个窗口间发送合成鼠标消息。可选测试 `selected_label_skia_gpu` 需要启用 `skia-gpu`，并通过 `RUVIS_TEST_LUID` 指定十进制适配器 LUID，对比两档缩放下的整图 RGB。实体触控笔、系统剪贴板所有权和辅助技术需要在目标平台单独验证。
