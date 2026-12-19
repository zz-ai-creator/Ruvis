# 弹层、对话框与提示

[文档导航](README.zh-CN.md) · [English](overlays.md)

`Scene::anchored_popup(owner, height, visual) -> Result<Handle, Error>` 需要已渲染且可用的触发器。非模态弹层跟随触发器宽度，必要时向上避让，不占用常规布局空间。按下选项时捕获选项，焦点留在触发器上。触发器和选项激活后的关闭由宿主决定。外部按压关闭弹层并继续派发到下方目标。取消时恢复触发器焦点，窗口失焦时清空焦点。宿主用 `active_popup()` 同步展开状态，负责选项、暂存值和提交策略。

## 锚点弹层与展开收起

- `anchored-overlay` 第 1 版提供 `scene.anchored_overlay(owner, width, height, gap, visual, modal, side)?`。先渲染锚点。宽高与非负间距使用逻辑像素。默认在下方打开，`side` 为真时优先右侧。空间不足时选择更宽裕的一侧并限制在视口内，窗口恢复后重新采用请求尺寸。关闭弹层时一并移除子树。用 `set_overflow_visible(panel, true, true)` 允许子节点阴影越过面板，最终仍按视口裁剪。
- `Input::Cancel` 和显式关闭在原焦点仍有效时将其恢复。Tab 关闭独立弹层并继续顺序导航。非模态弹层外部点击可将焦点移给目标控件。`focus_preserving_modality(h)?` 先完成待处理布局，再保持当前输入方式转焦。普通按键在调用监听器之前恢复键盘焦点指示。
- `menu-roles` 第 1 版新增 `Menu`、`MenuItem`、`MenuItemCheckbox(bool)`、`MenuItemRadio(bool)` 和 `Separator`。在禁用前调用 `set_focusable_disabled(h, true)?` 可保留聚焦与按键路由，禁用项不会触发激活。用 `set_tab_stop` 管理组内顺序焦点。
- `disclosure` 第 1 版提供 `set_has_popup(trigger, true)?`、`set_expanded(trigger, Some(open))?`、`set_controls(trigger, Some(panel))?`。可通过 `has_popup`、`expanded`、`controls` 和帧快照读取。目标被移除时自动清除关系，展开状态由应用更新。
- `focus_preserving_modality(h)?` 按最近一次输入方式移交焦点。鼠标点击已获键盘焦点的触发器时，触发器可以保留焦点指示，新菜单按鼠标方式获得焦点。

## 嵌套弹层

- `nested-overlays` 第 1 版依据锚点的布局祖先识别父层。用 `anchored_overlay(owner, width, height, gap, visual, false, true)?` 创建非模态侧向菜单。优先向右，空间不足时可向左翻转，并限制在视口内。
- `popup_parent()` 返回顶层锚点所在的弹层。`dismiss()` 和 `Input::Cancel` 退出一层。`dismiss_chain()` 返回关闭的层数，遇到无关弹层或非独立尺寸的父层时停止。删除祖先先销毁子层。
- 指针按下可退回父菜单项或离开整条菜单链。Tab 和 Shift+Tab 退出菜单链后从恢复的焦点继续遍历，在窗口内回绕。宿主维护展开状态，并通过 `set_controls` 将各触发器关联到对应的已挂载目标。移除目标会清空关联。

## 对话框与提示

`modal_layer(owner, visual)` 覆盖逻辑视口并限定焦点范围。所有者决定生命周期和后备焦点。通过 `Role::Dialog` 和 `set_aria_modal` 提供语义。`dismiss()` 关闭栈顶弹层，`dismiss_chain()` 关闭连续的独立弹层链。

`anchored_hint` 有独立的根节点。通过 `active_hint()` 查询，`dismiss_hint()` 关闭时保留焦点和指针捕获。使用 `on_hint_closed` 接收销毁通知。直接修改根节点的位置或高度可以保留子节点句柄。

[指针、键盘与焦点](input.zh-CN.md) · [无障碍与辅助技术](accessibility.zh-CN.md)
