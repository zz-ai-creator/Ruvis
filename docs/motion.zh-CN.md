# 过渡与动画时钟

[文档导航](README.zh-CN.md) · [English](motion.md)

- `timer` 和 `animate` 在界面线程执行。`tick` 处理到期回调，重复定时器跳过错过的周期。动画按实际经过时间推进，目标采样间隔为 16 毫秒。销毁节点会取消所属时钟。宿主等待 `deadline`，没有截止时间时等待外部事件。

确定性渲染时使用 `set_clock_time(Some(now))` 提供时间。单调推进时间戳，调用 `tick` 并渲染后再读取帧。传入 `None` 恢复实时时钟。

- `scene.transition(h, Transition::Opacity(0.), duration)?` 返回可用 `stop` 中断的时钟句柄。支持 `Opacity`、`Transform` 和纯色面板的 `Color`。重新定向会替换同一属性的旧时钟。默认线性插值，使用 `transition_eased` 可指定缓动曲线。角度按给定数值变化，最后一帧使用精确目标。桌面宿主负责调度，无窗口时调用 `tick` 后渲染。删除节点自动注销时钟。

## 宽度过渡

应用新目标样式前先读取当前宽度。两端均为百分比时，用 `sampled_width_percent(h)` 取得当前比例，应用目标后调用 `transition_width_percent(h, from, duration, ease)`。比例 0.25 表示 25%。每一帧都按当前包含块计算，父级改变尺寸时会同步调整。

其他单位先调用 `resolved_width(h)` 更新布局，无需绘制，再用 `sampled_width(h)` 读取符合盒模型的起始值。应用目标样式后调用 `transition_width(h, from, duration, ease)`。动画期间使用测量时的终点宽度，最后一帧恢复原目标单位。两种接口都会替换当前宽度时钟，保留高度动画。若只取消过渡，请先调用 `stop(clock)`，再应用新样式。

## 循环动画

`loop_translate_x(h, from, to, duration, ease)` 按自身当前宽度的比例平移。`loop_opacity(h, [start, middle, end], duration, ease)` 分别对前后半周期应用缓动。时钟按经过时间对周期取模，跳帧后仍保持时间相位。确定性播放时用 `set_clock_time(Some(start))` 设置起点，按绝对时间调用 `tick`。调用 `stop(id)` 保留最后一次采样，再用 `set_translate_x_fraction` 和 `set_opacity` 恢复静态值。

`ui::prefers_reduced_motion()` 读取 Windows 桌面的客户区动画设置。其他构建或读取失败时返回 false。宿主决定如何替换或停止动画。

## 高度与缓动

- `height-transition` 第 1 版提供只布局不绘制的边框盒高度测量 `resolved_height(h)?`，以及当前高度属性采样 `sampled_height(h)`。先记录当前值，再应用目标样式，最后调用 `transition_height(h, from, duration, easing)?`。末帧恢复目标尺寸，包括自动高度。`Transition::Height(px)` 以显式高度为终点。确定性回放时用同一递增时间序列调用 `set_clock_time(Some(now))` 和 `tick(now)`。传入 `None` 恢复实时时钟。
- `Easing::CubicBezier(x1, y1, x2, y2)` 先反解时间坐标，再采样输出。两个 x 坐标均须在 [0, 1] 范围内。

[绘制、裁剪与效果](style-api.zh-CN.md) · [桌面事件循环与窗口](desktop.zh-CN.md)
