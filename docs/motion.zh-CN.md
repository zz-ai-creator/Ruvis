# 过渡与动画时钟

[文档导航](README.zh-CN.md) · [English](motion.md)

- `timer` 和 `animate` 在界面线程执行。`tick` 处理到期回调，重复定时器跳过错过的周期。动画按实际经过时间推进，目标采样间隔为 16 毫秒。销毁节点会取消所属时钟。宿主等待 `deadline`，没有截止时间时等待外部事件。

确定性渲染时使用 `set_clock_time(Some(now))` 提供时间。单调推进时间戳，调用 `tick` 并渲染后再读取帧。传入 `None` 恢复实时时钟。

- `scene.transition(h, Transition::Opacity(0.), duration)?` 返回可用 `stop` 中断的时钟句柄。支持 `Opacity`、`Transform` 和纯色面板的 `Color`。重新定向会替换同一属性的旧时钟。默认线性插值，使用 `transition_eased` 可指定缓动曲线。角度按给定数值变化，最后一帧使用精确目标。桌面宿主负责调度，无窗口时调用 `tick` 后渲染。删除节点自动注销时钟。

同步起播时先用 `let saved = scene.clock_time();` 保存原值。仅在返回 `None` 时调用 `scene.set_clock_time(Some(now))` 固定同一宿主时间。启动全部轨道后用 `scene.set_clock_time(saved)` 恢复，即使发生错误也应恢复。已有虚拟时钟优先。

## 宽度过渡

应用新目标样式前先读取当前宽度。两端均为百分比时，用 `sampled_width_percent(h)` 取得当前比例，应用目标后调用 `transition_width_percent(h, from, duration, ease)`。比例 0.25 表示 25%。每一帧都按当前包含块计算，父级改变尺寸时会同步调整。

其他单位先调用 `resolved_width(h)` 更新布局，无需绘制，再用 `sampled_width(h)` 读取符合盒模型的起始值。应用目标样式后调用 `transition_width(h, from, duration, ease)`。动画期间使用测量时的终点宽度，最后一帧恢复原目标单位。两种接口都会替换当前宽度时钟，保留高度动画。若只取消过渡，请先调用 `stop(clock)`，再应用新样式。

## 循环动画

`loop_translate_x(h, from, to, duration, ease)` 按自身当前宽度的比例平移。`loop_opacity(h, [start, middle, end], duration, ease)` 分别对前后半周期应用缓动。时钟按经过时间对周期取模，跳帧后仍保持时间相位。确定性播放时用 `set_clock_time(Some(start))` 设置起点，按绝对时间调用 `tick`。调用 `stop(id)` 保留最后一次采样，再用 `set_translate_x_fraction` 和 `set_opacity` 恢复静态值。

`ui::prefers_reduced_motion()` 读取 Windows 桌面的客户区动画设置。其他构建或读取失败时返回 false。宿主决定如何替换或停止动画。

## 高度与缓动

- `height-transition` 第 1 版提供只布局不绘制的边框盒高度测量 `resolved_height(h)?`，以及当前高度属性采样 `sampled_height(h)`。先记录当前值，再应用目标样式，最后调用 `transition_height(h, from, duration, easing)?`。末帧恢复目标尺寸，包括自动高度。`Transition::Height(px)` 以显式高度为终点。确定性回放时用同一递增时间序列调用 `set_clock_time(Some(now))` 和 `tick(now)`。传入 `None` 恢复实时时钟。
- `Easing::CubicBezier(x1, y1, x2, y2)` 先反解时间坐标，再采样输出。两个 x 坐标均须在 [0, 1] 范围内。

## 多轨道动画

`motion-tracks` 第 1 版在同一场景时钟上调度类型化轨道。原有时钟、过渡与循环接口继续可用。

宿主可在生成代码前读取包清单中的 `package.metadata.ruvis.capabilities.motion-tracks`。第 1 版需要启用 `ui` 特性。缺少该字段时不能据此判定支持。

- 宿主负责 CSS 解析、层叠、补齐起止值、减少动态策略和反向缩时。Ruvis 接收类型明确的属性轨道。关键帧携带归一化时间点、属性值和通往下一帧的缓动曲线。宿主将 CSS 缓动关键字映射为标准三次贝塞尔控制点。
- `Scene::play_motion` 接收所属节点、`MotionTrack` 切片和共享的 `MotionTiming`，成功时返回 `ClockId`。修改前先校验整次请求，拒绝一次请求内的重复属性。在同一时间戳采样并仅替换重叠属性。请求失败时完整保留原轨道，部分替换后旧 ID 仍可采样剩余轨道。
- `Scene::sample_motion` 按当前场景时间采样，包括两次 tick 之间的时刻。`MotionSample` 返回阶段，并为每条存续轨道返回从零开始的分段索引、段内线性进度、缓动进度和类型明确的当前值。反向缩时使用被中断轨道的缓动函数输出。取消时可选择冻结当前采样值或恢复最新底层样式。
- 以单调递增的经过时长和整数纳秒判定边界。唤醒间隔不决定进度。到达中间关键帧时进入下一段，进度为零。终点属于最后一段，进度为一。时长为零时立即应用终点。
- 每轴平移按逻辑像素加当前未变换边框盒相应尺寸的比例计算。旋转保留多圈弧度，缩放分轴表示。围绕已解析的原点依次组合独立平移、旋转、缩放和保持书写顺序的变换列表，原点默认居中。绘制、命中和新旧损伤范围共用同一采样变换。

### 时间和优先级

`MotionTiming` 使用有符号纳秒延迟、单轮时长、非负循环次数（可为小数或正无穷）、方向、填充模式和层号。默认播放一次，结束后保持终值。较高层仅在生效时覆盖低层。同层替换按属性进行。请将四边简写统一展开后再与单边轨道组合。

`pause_motion` 排除暂停时间，`update_motion` 保留起点与暂停状态。结束后不再唤醒，仍可采样。取消、完全替换或删除所属节点后，采样返回 `None`。`presented_motion` 读取最近一次应用的时间，用于核对提交延迟期间的画面。

用 `motion_base` 读取显式底值，自动尺寸和缺省变换返回 `None`。样式变化使用 `set_motion_base`，独立变换可用 `clear_motion_transform` 清除。`set_opacity` 更新底值，`set_transform` 提供基础变换。变换列表轨道临时覆盖基础变换，独立平移、旋转与缩放在列表之外组合。`Freeze` 保存当前胜出轨道的采样到底值，`Restore` 保留底值。移除上层后其他生效层仍优先。

### 属性与渲染边界

- 文字前景、面板背景、三停点线性背景渐变、上右下左边框颜色、统一圆角和多层外阴影沿用原生绘制接口。变换列表的操作类型和顺序须匹配，矩阵按系数插值。
- 尺寸、定位、间距、内外边距通过布局系统更新。纯百分比保留为布局比例，混合长度按最近布局的父盒尺寸换算。自然尺寸可使用上文的宽高过渡。
- `Path` 插值闭合状态和三次段数相同的对应轮廓，以非零绕组填充。`OffsetPath` 按自适应折线弧长移动，可按切线旋转。坐标相对原变换原点，闭合路径循环，开放路径限制在端点之间。
- Skia 在回放绘制记录时应用变换。测试桌面 GPU 时记录 `gpu_renderer` 和 `gpu_fallback`。

运行 `cargo run -p ruvis --features desktop --example motion` 检查实窗。Windows 下启用 `skia-gpu` 并在 `--` 后传入当前适配器的十进制 LUID。示例在首帧后启动时钟，仅为验收启用读回。测试 `motion_tracks` 中的 `skia_gpu_motion_frames` 需显式运行忽略项，可用 `RUVIS_TEST_LUID` 指定适配器。

任一轨道到期都会唤醒场景。即使只有短轨道到达终点，所有运行中的轨道也按同一时间戳采样。已结束和暂停的轨道保留最近一次应用的时间。历史五轨实窗测试逐帧核对了经过时间、截止时刻、分段索引、透明度、旋转和缩放，覆盖软件渲染 73 帧和 Intel ANGLE D3D11 65 帧。此项检查验证动画状态，不衡量像素一致性。

### 分数位移与路径覆盖率

三次路径先通过细分估算弧长，再按插值后的参数计算曲线位置和切线。在 Skia CPU 与 Vulkan 上分别核对分数平移和边缘覆盖。

任一端点使用 `MotionValue::DiscreteGradient` 时，缓动进度达到 0.5 即切换图像。两个 `Gradient` 端点之间连续插值。`Scene::set_gradient_dither` 在设备空间启用 RGB 有序抖动。`Scene::set_compositor_opacity` 在呈现时将动画透明度截断为八位，静态透明度和轨道采样值保持原精度。两个选项默认关闭。

历史双主题浏览器对照的 16 帧共 96 个裁区完全一致，包含三角形形变和亚像素阴影。独立的 96 × 32 渐变在五条轨道和六个采样时刻均完全一致。有序抖动路径在选择色标前按 [Ganesh 线性渐变规则](https://github.com/google/skia/blob/main/src/gpu/ganesh/gradients/GrGradientShader.cpp#L1108-L1119) 处理像素中心与色标重合的情况，再使用共享网格量化算法。

### 共享验收向量

未指定时采用线性缓动。在可控时钟及软件、Skia Vulkan 实窗下核对中间值与画面，记录实际时间戳和渲染器。

| 输入 | 预期采样 |
| --- | --- |
| 1 秒从零旋转一圈 | 250 毫秒为 π/2，1 秒为 2π。 |
| 1 秒内透明度从 0 到 1 | 500 毫秒为 0.5。 |
| 1 秒内在 0%、30%、100% 设置透明度 0、1、0 | 300 毫秒进入索引 1 的分段，进度为 0，值为 1。650 毫秒时值为 0.5。 |
| 200 毫秒平移 0 到 20px，80 毫秒反向 | 从 8px 返回，旧段缓动进度为 0.4，首次线性反向耗时 80 毫秒。 |
| 200 毫秒内缩放从 0.8 到 1，透明度从 0 到 1 | 100 毫秒时缩放为 0.9，透明度为 0.5。替换透明度后仍可用旧 ID 采样缩放。 |

还需覆盖边界前后各 1 纳秒、跳帧、非线性反向、百分比平移中调整尺寸、非法替换、两种取消方式、隐藏、卸载和减少动态。

[绘制、裁剪与效果](style-api.zh-CN.md) · [桌面事件循环与窗口](desktop.zh-CN.md)
