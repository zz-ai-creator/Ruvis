# 损伤、缓存与呈现

[文档导航](README.zh-CN.md) · [English](rendering.md)

## 移动元素时的局部重绘

自行管理像素缓冲区时，将元素移动前后的边界分别传给 `Damage::invalidate`，以便下一帧清除旧位置并绘制新位置。`Damage::take` 返回裁剪后的单个包围矩形并清空记录。两处变化相距较远时，矩形也会包含中间未变化的像素。调整画布大小后，重建跟踪器并调用 `invalidate_all`。

[Damage 示例](../crates/ruvis/src/geometry.rs)使用物理像素，矩形不含右边界与下边界。

## 阅读帧统计

`Stats::painted` 统计与损伤区域相交的绘制项，`rasterized` 统计光栅缓存未命中次数。直接填色可以在零未命中时完成重绘。排查局部更新时，应同时查看损伤包围盒、各个呈现区域和最终像素。移动元素还要检查旧边界与新边界。

## 绘制策略

`Stats::damage` 保留总外接矩形，`Stats::regions` 给出互不重叠的绘制区域。出现第 17 块离散区域时合并为总外接矩形。原生缓冲区可以复用时仅复制变化区间，超过四块时合并提交，其他缓冲区年龄完整复制。`painted` 统计每块区域中的绘制次数，背景可能计入多次。直接填充不产生栅格缓存未命中。

## 资源策略

`Scene::set_render_cache_budget(bytes)` 默认每场景 16 MiB，下调立即回收，设为零关闭两类复用。预算覆盖 `render_cache_bytes()` 统计的保留像素，不含元数据、帧缓冲、活动快照、字体和节点位图。最多缓存 128 项，每项不超过 200 万像素。持续修改渐变本身可能反复失效。首次填充即使只损伤局部也会生成整个局部矩形。变换、装饰、圆角面板和半透明色标沿用通用绘制路径。

按帧查看 `Stats::gradient_hits`、`gradient_builds`、`backdrop_hits` 和 `composition_bytes`。每个损伤区域中的一次复用计为一次命中。背景缓冲复用节省分配，仍需复制当帧背景。填充缓存不包含子节点。运行 `cargo test --locked --features desktop --lib --test composition` 验证。

## 提交策略

`wake.set_update_interval(Duration::from_secs_f64(1.0 / 60.0))` 可限制后台更新的呈现频率，默认间隔为零。写入仍在界面线程按顺序处理，仅合并重绘请求。输入、窗口重新显示、尺寸变化和定时器可以提前呈现。没有待处理工作时不设置周期性唤醒。

对照测试应区分窗口显示前的软件提交和显示后的首次提交，分别测量队列延迟与绘制耗时。使用相同更新频率采样 CPU，确认资源和各状态图像一致后再计时。参见[回归测试](../crates/ruvis/tests/performance.rs)。

[性能分析与基准测试](profiling.zh-CN.md) · [Windows GLES 与 ANGLE D3D11](gles.zh-CN.md)
