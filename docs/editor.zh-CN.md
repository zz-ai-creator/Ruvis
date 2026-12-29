# 文本编辑与输入法

[文档导航](README.zh-CN.md) · [English](editor.md)

在面板上调用 `Scene::text_field` 或 `Scene::text_area`。通过 `Scene::editor(h)` 读取已提交文字，使用 `Scene::edit` 发送编辑命令。重新创建编辑器会重置历史。

`Editor::display` 将预编辑串临时显示在选区位置。预编辑偏移使用 UTF-8 字节位置。清空预编辑串、取消或失焦时丢弃临时内容。一次非空提交替换选区并产生一次撤销记录，最多保留 100 条。

桌面宿主为焦点输入框启用系统输入法，布局和水平滚动后提供光标的物理区域。系统管理候选词，渲染器为预编辑串绘制下划线，AccessKit 提供已提交内容。方向键按逻辑顺序以扩展字素簇移动，Shift 扩展选区。支持 Home、End、退格、删除、指针拖选和常用编辑快捷键。Windows 剪贴板使用 `clipboard-win`，其他桌面平台使用 `arboard`。写入失败时保留选中文字。

## 文字与表单控件

下列能力的版本均为 1。宿主负责导航目标、表单提交、校验、分组和绑定值。渲染器直接接收角色与样式。

| 能力 | Scene 接口 | 行为 |
| --- | --- | --- |
| `document-roles` | `control`、`button_key` | `Heading(1..=6)` 和 `Form` 描述文档结构，不进入 Tab 顺序。`Link` 在 Enter 按下时激活，空格两沿均消费且不激活。 |
| `text-runs` | `set_text_runs` | 设置文字叶节点的视觉对象后传入 `TextRun` 列表。各段依次拼接。传空列表恢复统一样式并保留当前文字。 |
| `editor-resize` | `text_area`、`set_resize`、`resized_size` | 多行编辑器默认 `ResizeMode::Both`，另可选 `None`、`Horizontal`、`Vertical`。布局后可读逻辑边框盒尺寸，后续布局变更保留用户调整过的轴。 |
| `password` | `text_field`、`set_password` | 首帧前启用。按字素遮罩，覆盖输入法预编辑。受保护字段禁止剪贴板导出，不在快照与无障碍值中提供原文。 |
| `form-indicators` | `set_native_appearance`、`set_select_indicator`、`set_progress` | 先注册角色。复选、混合复选、单选和进度指示可在空视觉或面板上显式启用。选择器箭头可指定颜色或移除。 |

拖拽柄位于右下角，拖动时保留焦点。当前不切换系统光标，也不随书写方向镜像。固定尺寸使用 `ResizeMode::None`。Windows 上使用布局内边距的不透明 RGB 面板可通过 `set_editor_subpixel` 请求 LCD 渲染。密码遮罩自动请求，其他不适用的表面保留灰度渲染。展示内容使用 `Editor::display_text`。应用访问器和撤销历史仍保留明文，应避免导出编辑器原始状态或把内容写入日志。

编辑器默认字号为 16 个逻辑像素，字重为 400，水平内缩 10 个逻辑单位。挂载后可通过 `Scene::set_editor_font(h, size, weight)` 配置字体，并用 `Scene::set_editor_layout_padding(h, true)` 启用布局解析的四边内边距与边框，支持显式零内边距。`Scene::set_text_style` 提供字体族、行高和物理对齐方向。右到左布局将起始对齐解析为 `TextAlign::Right`。字形顺序由文字塑形决定。单行编辑器直接在内容区域内居中字体框，避免奇数行距引起基线偏移。多行编辑器保留行框定位。编辑器在字形栅格化时使用包含小数部分的水平起点。

使用 Tab 或 Shift+Tab 进入单行编辑器时全选已提交文本。指针按压按位置放置插入符。直接请求焦点和多行编辑器沿用原有选区行为。

编辑器聚焦时，选中文字使用白色前景和半透明蓝色背景。选区与当前底色合成，透明输入框会使用后方父元素的底色。失焦时隐藏高亮并保留选区范围。

能力 `field-state` 提供三个独立属性。

- `Scene::set_editor_placeholder(h, Option<String>, Ink)` 设置占位提示，使用 `Editor::placeholder()` 读取。预编辑或已有内容时隐藏提示。提示不进入选区、可访问值或编辑历史。
- `Scene::set_editor_read_only(h, bool)` 保留焦点、选择和复制能力。宿主可用 `Editor::is_read_only()` 在访问剪贴板前拦截剪切与粘贴。只读模式取消预编辑，阻止修改、撤销和重做，保留原历史。
- `Scene::set_invalid(h, bool)` 设置验证状态，通过 `Scene::is_invalid(h)` 读取。宿主决定样式，验证失败不影响禁用和只读状态。

快照分别提供 `placeholder`、`read_only` 和 `invalid`。桌面适配层将三项状态传给 AccessKit。

[指针、键盘与焦点](input.zh-CN.md) · [WebAssembly 与浏览器输入](web-settings.zh-CN.md) · [无障碍与辅助技术](accessibility.zh-CN.md)

[多行编辑器窗口化](editor-runtime.zh-CN.md)
