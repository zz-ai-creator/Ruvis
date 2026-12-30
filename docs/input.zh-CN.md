# 指针、键盘与焦点

[文档导航](README.zh-CN.md) · [English](input.md)

`Scene::on_key` 为每个句柄注册一个逻辑按键监听器，`Scene::route_key` 在模态作用域内从焦点目标向上冒泡 `KeyInput`。监听器收到原目标、逻辑键、按下或释放、重复标记以及 Shift、Control、Alt 和 Meta 修饰键。返回 true 表示消费事件。输入法预编辑期间由输入法接管按键。无窗口调用方分别处理键盘路由和平台默认动作。

捕获指针后，任一轴移动达到 4 个物理像素时可以尝试拖动。仅当监听器接受 `Gesture::Drag` 才进入拖动状态。无人接管时，仍可在原目标内释放并触发点击。已接管的拖动以放下或取消结束。滚动条拖动与编辑器选区使用各自的几何规则。

桌面与无窗口宿主在按键事件未被消费后调用 `Scene::button_key(&KeyInput) -> Option<bool>`。`None` 继续其他默认处理，`Some(false)` 停止处理，`Some(true)` 派发一次 `Input::Activate`。按钮在 Enter 按下或配对的空格释放时激活。失焦或取消会清除空格按下状态。

默认焦点环跟随键盘焦点可见性。提供自定义可见指示时，可调用 `Scene::set_focus_ring(h, false)` 关闭默认绘制。焦点、可访问性和 `ControlState::focus_visible` 保持不变。

使用 `Scene::set_inset_outline(h, Some((width, ink)))` 在子元素之上绘制向内的描边。描边跟随面板圆角，不占用布局空间。传入 `None` 恢复默认焦点环策略。

键盘聚焦后在同一控件按下并释放指针，焦点指示保持可见。按压其他控件时切换为指针焦点。

`Scene::hovered() -> Option<Handle>` 返回当前模态作用域内指针下最上层的可交互控件。指针捕获不覆盖悬停命中。宿主可据此沿自身祖先链传播悬停样式。

样式命中使用 `Scene::hovered_node()`，按绘制顺序包含非交互元素。`Scene::pressed_node()` 在指针移动时保留最初按下的元素，释放、取消、窗口失焦或移除时清除。两者均遵守模态作用域。宿主可以沿元素树向上传播状态，控件激活仍使用原有路由。

禁用状态控制输入资格。组透明度由 `set_opacity` 显式设置。透明度为 0.7 时，白底上的 #e0e0e0 合成为 #e9e9e9，#292929 上的 #424242 合成为 #3a3a3a，黑底上的 #3ff23f 则取决于绘制方式。单独的纯色填充或边框先预乘再量化，结果为 #2ca92c。填充和边框一起绘制时先合成再应用组透明度，结果为 #2caa2c。默认焦点环在指针捕获期间仍使用指定强调色。高对比度调色板和非对称焦点装饰由宿主提供。

## 监听器生命周期

若绑定可能先于节点卸载，可使用场景的 `listen_key`、`listen_shortcut`、`listen_gesture`、`listen_contact`、`listen_touch_gesture`、`listen_drag_source` 或 `listen_drop`。这些方法返回 `Result<ListenerId, Error>`。原有 `on_*` 方法仍返回 `Result<(), Error>`。除快捷键按不同 `Shortcut` 独立注册外，每个节点每种监听只保留一个注册。替换注册会使旧令牌失效。需要多个回调时，宿主可在同一个监听器内分发。

```rust
let id = scene.listen_key(node, |_, key| key.pressed && key.key == "F1")?;
assert!(scene.unlisten(id));
assert!(!scene.unlisten(id));
```

将令牌与绑定一起保存。丢弃令牌不会自动卸载。请在事件分发之外调用 `unlisten`，回调内的卸载请求应排队处理。令牌过期、节点已删除或场景不匹配时返回 false。移除节点会清理其注册。`clear_shortcuts` 仍清除指定节点上的所有快捷键。

鼠标、笔和触摸的原始接触使用 `listen_contact`，高层指针动作用 `listen_gesture`。卸载捕获中的原始监听器会取消其接触，共用该接触流的触摸识别器仍可继续工作。卸载识别器会清除长按唤醒并取消已认领的手势。新监听器从下一次接触开始接收事件。卸载已认领拖动的处理器会取消拖动，不触发点击。当前放置目标卸载时收到一次离开通知，下次命中测试可选中祖先。卸载拖动源会解除待启动的拖动并终止其活动传输。

## 控件默认行为

按键先交给 `route_key`，未处理时交给 `button_key`。仅在返回 `Some(true)` 时派发 `Input::Activate`。复选和单选控件在空格释放时激活，通过 `control` 回写选中状态。宿主可组合 `Select(expanded)`、`Option(selected)`、`set_controls` 和锚定弹层，负责活动选项和跳过禁用项。选择器和可编辑组合框默认向无障碍树公开列表框。调用 `set_has_popup(trigger, true)` 显式声明菜单，清除标记后恢复默认值。仅改变控件关联关系不会改变弹层类型。进度最大值必须是有限正数，有限进度值限制在有效范围内，传入 `None` 启用不确定进度动画。

[文本编辑与输入法](editor.zh-CN.md) · [弹层、对话框与提示](overlays.zh-CN.md) · [无障碍与辅助技术](accessibility.zh-CN.md)
