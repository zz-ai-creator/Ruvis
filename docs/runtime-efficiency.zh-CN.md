# 运行时性能与资源效率

> **历史记录。** 下文的构建命令、接口和测量只适用于原测试版本。当前请查阅[桌面 Skia CPU 与 Vulkan](skia-gpu.zh-CN.md)、[浏览器 Skia CPU](web-settings.zh-CN.md)和[外部表面](surfaces.zh-CN.md)。

[English](runtime-efficiency.md) · [启动性能](application-performance.zh-CN.md) · [设备生命周期](device-lifetime.zh-CN.md)

## 架构与实施计划

1. P6-1 分离输入排队、帧内 CPU 工作、提交和 EGL 等待。交换阻塞时间不能代表 GPU 执行时间。
2. P6-2 桌面默认同步呈现。为按需刷新的 Windows 应用提供显式零间隔选项，不引入空闲轮询。
3. P6-3 定高虚拟列表替换文字时保留句柄与布局盒。自定义布局仍执行正常测量。
4. P6-4 软件合成跳过无变换图层中的透明区块，保留预乘混色和损伤裁剪精度。
5. P6-5 仅在逻辑行重叠且标签完全匹配时转移光栅结果，不持有离屏内容，保留行回调与语义身份。
6. P6-6 高峰后回收临时存储，保留显式预算。
7. P6-7 着色器准备期间避免无用的表面分配，分别测量 ANGLE 冷启动与缓存启动。
8. P6-8 用 Settings 和 Web Settings 回放交互，对比双卡和软件，保留原设备与呈现门禁。外部应用需独立联编后才可归因。

## 接口与边界

桌面 Scene 开启 `set_render_timing(true)` 可获得额外设备诊断。排队输入的 `queue_time` 与 `present_time` 相加得到排队至呈现的时间。后者包含 `swap_time`，ANGLE 下其中含 `egl_time`。这些值是主机经过时间。有 EXT_disjoint_timer_query 时，`device_ns` 给出最近已完成的早期 GPU 样本，范围从场景提交到最后一批实例，不含呈现拷贝。最多四个查询在途，不轮询、不强制同步、不读取像素。不可用或计时中断不记为零。

Windows GLES 可在绘制前调用 `scene.set_immediate_present(true)` 请求零交换间隔。表面重建后重新应用，关闭时恢复间隔一。驱动可以限制间隔。此选项可能产生撕裂、功耗增加或提交积压，仅建议用于按需重绘。交换更早返回不能证明屏幕显示延迟同幅下降。

定高简单文字行把当前回调结果与上一帧同一逻辑索引的内容比较。内容变化、字形相位变化、自定义换行、选区或非标准布局会限制复用。句柄和事件顺序保留，按键定位和不等高布局语义不变。至少 1 MiB 的软件临时空间连续 120 次提交未使用时释放。边长超过 512 像素的图集连续 120 次提交未用后，在下一个帧边界回收。再次需要时按需分配，不唤醒空闲窗口。

```powershell
cargo build --locked -p ruvis --release --features desktop,gles --example settings
cargo test --locked -p ruvis --release --features desktop,gles --test motion fixed_label_soak -- --ignored --nocapture
python -B tools/settings/build.py --release
python -B tools/settings/scroll.py $previous $settings --rounds 11 --target
python -B tools/application_performance.py $settings $intel $nvidia --rounds 5 --chrome $chrome --runtime --targets
```

## Windows x64 · Settings

在同机 Release 环境对比主线 `7a66f7f` 和候选。十万行、七个槽位的软件滚动交替 11 轮，每轮 300 次。逐轮中位数再取中位数，259.1 → 128.5 µs，下降 50.4%，P95 为 300.8 → 144.6 µs，P99 为 328 → 160 µs。该测试不含窗口交换。

下表单位为毫秒。各模式五轮，每轮 120 次滚动，剔除前 20 次后分别统计中位数和 P95，再取五轮中位数。桌面从排队计到呈现返回，浏览器从事件派发计到提交返回，排除等待下一帧的时间。就绪列记录最终后端首次提交。两卡均用 ANGLE D3D11，WebGL2 用 Intel UHD。驱动与电源状态会影响启动。

| 模式 | 首帧 | 就绪 | 滚动 | 滚动 P95 |
|---|---:|---:|---:|---:|
| software | 52.637 | 52.637 | 0.359 | 0.457 |
| gpu Intel UHD | 86.159 | 86.159 | 6.847 | 7.035 |
| progressive Intel UHD | 52.805 | 80.845 | 6.858 | 7.025 |
| immediate Intel UHD | 80.062 | 80.062 | 0.455 | 1.271 |
| gpu RTX 3060 Laptop | 833.574 | 833.574 | 6.849 | 7.103 |
| progressive RTX 3060 Laptop | 52.365 | 541.209 | 6.841 | 7.084 |
| immediate RTX 3060 Laptop | 341.842 | 341.842 | 0.638 | 0.967 |
| web-software | 162.600 | 162.600 | 2.500 | 2.900 |
| webgl2 | 171.800 | 171.800 | 0.900 | 1.200 |

桌面直接 GPU 路径的 EGL 等待和异步设备计时中位数（µs），按同步 / 零间隔排列。每组汇总五轮稳态样本。

- Intel UHD · EGL 6498.0 / 140.5 · GPU 429.22 / 175.0
- RTX 3060 Laptop · EGL 6555.0 / 395.5 · GPU 22.53 / 23.52

同卡三种呈现方式的独立验证帧逐字节一致。桌面每个滚动样本布局与测量均为零，光栅化计数至多一。百万行压力测试在 1.25× 下滚动 2 万次，往返后逐像素一致，场景像素存储最终 541248 字节，峰值 578112 字节，仅统计场景管理的像素。

隔离联编的 RV-Explorer 在分别包含一万和十万项的目录各捕获 48 个滚动帧，呈现阶段中位数为 2.089 和 1.904 ms。独立 Vaymuu 场景编辑器三次启动均在 Intel ANGLE 下呈现，日志零回读，窗口可见中位数 53.94 ms。两项为应用冒烟测试，未做同源版本间加速归因。

原有应用和窗口检查通过。离屏效果的配对软件、GPU 与 WebGL2 性能对照通过，**设备启动门禁仍失败**。Intel / NVIDIA 的磁盘缓存初始化分别为 32.78 / 253.62 ms，均超过 30 ms。冷首帧分别为 232.88 / 193.54 ms，Intel 超过 200 ms。预建设备后初始化仅需 1.37 / 1.06 ms，但计入准备的总耗时为 58.64 / 274.84 ms。预热只能把部分成本移出关键路径。继续用原门禁独立评估。
