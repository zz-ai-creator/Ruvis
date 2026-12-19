# 无障碍与辅助技术

[文档导航](README.zh-CN.md) · [English](accessibility.md)

## 语义树

用 `Scene::control` 注册控件。名称、值和角色状态应与画面同步。按钮名称说明操作，`set_aria_pressed` 表达持久切换状态，与指针短暂按下分开。用 `set_accessibility_hidden` 从无障碍树排除装饰子树，保留布局和绘制。如果还要移出布局和输入路径，使用 `Display::None`。

渲染后读取 `snapshot()`，再检查平台无障碍树。桌面适配器可以将独立文字叶节点公开为标签，已有语义父节点可能已提供该名称。键盘焦点与激活行为需要单独测试。

`Scene::set_accessible_value(h, Option<String>)` 单独设置可访问值。`Scene::accessible_value(h)`、快照和 AccessKit 优先读取编辑器已提交的文本。`Scene::set_editor_color(h, Ink)` 更新文字与插入符颜色，保留编辑历史。编辑器面板复用通用面板的边框和背景。

## Windows 焦点事件

焦点事件由 AccessKit 树中的焦点节点变化驱动。窗口已显示后才接入的部分托管 UI 自动化客户端需要窗口注册通知。Windows 适配器在首次从根节点成功导航至真实子节点时，通知客户端子树已可用。查询占位节点、空树或重复遍历均不会重复通知。

## 组合控件与字段描述

- `composite-roles` 第 1 版提供 `Role::Tab(selected)`、`Role::TabList`、`Role::RadioGroup`、`Role::ProgressBar`、`Role::CheckboxMixed` 的原生无障碍映射。用 `set_accessible_value` 提供进度文字。容器及进度条不响应聚焦或激活。选项卡沿用按钮的键盘激活行为，混合态复选框在释放空格时激活。
- `tab-stop` 第 1 版提供 `scene.set_tab_stop(h, enabled)?`。交互控件默认参与顺序导航。组内只启用一个停留点，移动时更新停留点并调用 `scene.dispatch(Input::Focus(h))`。应用管理方向键策略和选中状态。跳过的成员仍可被指针和显式聚焦访问，Tab 与 Shift+Tab 从其显示位置继续。
- `field-description` 第 1 版提供 `set_required(h, bool)?`、`required(h)`、`set_accessible_description(h, Option<String>)?` 和 `accessible_description(h)`。快照和 AccessKit 分开提供描述、名称与值。宿主负责解析描述引用并执行校验。

[指针、键盘与焦点](input.zh-CN.md) · [文本编辑与输入法](editor.zh-CN.md)
