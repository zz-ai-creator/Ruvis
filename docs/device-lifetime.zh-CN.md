# 窗口启动与 GPU 设备生命周期

> **历史记录。** 下文的构建命令、接口和测量只适用于原测试版本。当前请查阅[桌面 Skia CPU 与 Vulkan](skia-gpu.zh-CN.md)、[浏览器 Skia CPU](web-settings.zh-CN.md)和[外部表面](surfaces.zh-CN.md)。

[English](device-lifetime.md) · [运行时性能](runtime-efficiency.zh-CN.md)

## 架构与实施计划

1. P7-1 用 RUVIS_ANGLE_TRACE 区分动态库、平台显示句柄、EGL 设备初始化、配置、上下文、表面绑定与程序链接。显卡唤醒只能计入驱动调用，不推断硬件电源状态。
2. P7-2 在同一事件线程按适配器选择复用显示设备。默认适配器与指定 LUID 分开管理。
3. P7-3 多窗口保留独立上下文、交换链、图集与像素。由多窗口事件循环在窗口间隙短暂持有设备，同一时刻最多一个空闲设备。
4. P7-4 缓存以驱动、适配器和着色器源码区分，损坏或驱动拒绝时淘汰并重新链接。
5. P7-5 简单窗口可选择先按需提交软件帧，达到指定帧数后在下一次实际重绘时创建 GPU。共享纹理必须直接走硬件。
6. P7-6 关闭窗口后立即销毁上下文，保活期限使用事件循环定时唤醒。内存压力、挂起和退出释放保活引用。
7. P7-7 保留失败时整帧重试和回退。支持显式请求重建，处理设备切换和挂起恢复。
8. P7-8 在双卡验证前后窗口、按需切换及释放，复跑软件、ANGLE 和 WebGL2 应用与原始性能门禁。

## 使用与验证

Windows 桌面启用 `gles` 后，在创建窗口前配置 Scene。软件仍为默认路径。下面的两个选项可以单独使用。

```rust,ignore
scene.prefer_angle(true);
scene.set_angle_start_delay(2);
scene.set_angle_retention(std::time::Duration::from_secs(5));
```

延迟以成功提交的软件帧计数，`Stats::provisional` 标明过渡帧。示例中的第三次重绘才会同步打开设备。静止界面不会为耗尽计数主动刷新。设置为零恢复正常启动策略。渐进启动适合需要后台准备的持续工作负载。延迟启动适合可能只绘制一两帧的短命窗口。不能把首次软件帧计作 GPU 就绪。

保活仅用于 Windows 多窗口宿主。默认零，最大 30 秒。只有窗口关闭且仍有事件循环时才有跨窗口收益。匹配的首次重绘取走保活引用，新的引用来自新上下文。打开失败也会释放临时引用。其他活跃窗口仍可持有同一设备。真实显存和电源状态取决于驱动，不建议长期保活独显。

`scene.request_angle_reset()` 标记下一次桌面重绘重建上下文并请求整帧损伤。宿主负责调度该帧。共享设备仍由所有引用共同持有。物理设备丢失时可能需要所有使用该设备的窗口共同释放。测试注入交换失败，不涉及系统睡眠、真实驱动重置或热拔插。

```powershell
cargo build --locked --release -p ruvis --features desktop,gles --example effect_matrix --example settings
python -B tools/device_lifetime.py $app $intel $nvidia --rounds 5
python -B tools/window_start.py $app $intel $nvidia --rounds 5
python -B tools/gpu_start.py $app $intel $nvidia --chrome $chrome --startup-targets --baseline $baseline
python -B tools/application_performance.py $settings $intel $nvidia --chrome $chrome --runtime --targets
```

## 设备隔离和复测

双显卡切换时，保留另一个窗口可发现同一进程内的设备别名。探针保持窗口 B 在原适配器上，在窗口 A 中切换到另一张卡并切回。仅传 D3D LUID 时，第二次查询返回相同的 EGL 显示句柄，实际渲染器未改变。支持 `EGL_ANGLE_platform_angle_device_id` 时，同时以 LUID 高低位设置通用设备标识。若仍发生句柄冲突，在初始化前返回错误，避免错误终止另一个显示设备。硬件选择以实际渲染器为准。参见 [ANGLE 平台属性](https://github.com/google/angle/blob/main/include/EGL/eglext_angle.h) 和 [显示对象查找](https://github.com/google/angle/blob/main/src/libANGLE/Display.cpp)。

用 `cargo test --locked -p ruvis --all-features --lib --no-run` 构建，在测试程序旁放置匹配的 ANGLE 库。指定两个不同的 `RUVIS_TEST_LUID` 和 `RUVIS_OTHER_LUID`，运行 `--ignored --nocapture --test-threads=1 swap_failure_replays_then_falls_back`，交换两者重测。两卡型号不同才适用渲染器字符串差异断言。测试先注入一次交换失败，再连续注入两次，验证重放、回退、重建和双向切换。读回仅用于正确性验证。

性能探针使用一个软件控制窗口，先后打开两个 GPU 子窗口。第二个窗口在第一个关闭后间隔 20 ms 打开。计时从请求创建到首次硬件呈现返回，不含间隔。独立控制组验证延迟两个软件帧后才加载 ANGLE，以及 60 ms 保活在 250 ms 间隔后失效。每轮检查实际渲染器、二进制命中、上下文数量和初始化次数。日志和分段结果位于 Cargo 目标目录的 `device-lifetime` 下。

## Windows x64 · ANGLE D3D11

五轮交替运行，第二个窗口从请求到首次 GPU 呈现的耗时中位数如下，单位毫秒。两种策略均使用相同程序缓存。第二个窗口均命中缓存且没有源码链接。保活时每对窗口只初始化一次显示设备，两种策略都创建两个上下文。

| 设备 | 立即释放 | 保活 5 秒 | 降幅 | 无保活时第二次 eglInitialize |
|---|---:|---:|---:|---:|
| Intel UHD | 56.432 | 26.528 | 53.0% | 21.934 |
| RTX 3060 Laptop | 315.436 | 48.108 | 84.7% | 245.024 |

Settings 五轮中位数，单位毫秒。每轮 120 次滚动，跳过最初 20 次计算稳态。桌面计至呈现返回，浏览器计至提交返回。浏览器 WebGL2 使用 Intel UHD。每张卡直接启动、渐进启动、零间隔三种模式的验证图逐字节相同。存在其他构建负载，跨轮启动数据有波动。保活仅影响同一进程后续窗口，不能推算冷启动收益。

| 模式 | 首帧 | 最终后端就绪 | 滚动 | P95 |
|---|---:|---:|---:|---:|
| software | 62.582 | 62.582 | 0.376 | 0.484 |
| gpu Intel UHD | 114.284 | 114.284 | 6.911 | 7.109 |
| progressive Intel UHD | 98.225 | 103.275 | 6.907 | 7.120 |
| immediate Intel UHD | 97.850 | 97.850 | 0.428 | 2.143 |
| gpu RTX 3060 Laptop | 882.221 | 882.221 | 6.908 | 7.259 |
| progressive RTX 3060 Laptop | 78.502 | 564.134 | 6.907 | 7.257 |
| immediate RTX 3060 Laptop | 367.038 | 367.038 | 0.756 | 0.957 |
| web-software | 201.500 | 201.500 | 2.900 | 4.000 |
| webgl2 | 205.700 | 205.700 | 1.100 | 1.400 |

应用、窗口、配对软件和双卡及 WebGL2 稳态门禁通过。对 P5 基线的 11 轮软件滚动中位数为 386.9 → 174.4 µs，属于累计收益。**设备启动门禁仍失败**。Intel / NVIDIA 的冷首帧为 182.39 / 182.53 ms，达到低于 200 ms 的目标。磁盘缓存初始化为 33.28 / 262.42 ms，均超过 30 ms。预建后初始化为 1.58 / 1.09 ms，计入准备与首帧则为 66.40 / 272.92 ms。设备初始化不能通过隐藏预热时间计为达标。

独立 Vaymuu 场景编辑器在 Intel ANGLE 三次呈现均报告零回读，窗口可见时间中位数 56.63 ms。此时间早于最终场景提交。外部应用只做隔离联编和回归，未修改应用的默认策略。

RV-Explorer 软件路径按一万 / 十万项分别发送 48 次滚动。仅投递消息时，候选记录到 17 / 0 和 0 / 0 个含滚动变化的帧。启用原脚本的物理光标模式后首次为 46 / 48，同机 P6 对照为 46 / 48，P7 再测为 48 / 48。严格断言不变，保留首次失败和输入环境波动，无法从这些数据判断应用性能变化。

## Windows 设备电源与首屏

在空闲的 Windows x64 桌面运行以下命令。将 ANGLE 目录和本次开机的独显 LUID 换成本机值。采集使用独立命名的 ETW 会话，需要会话权限。原始 ETL 与 XML 包含系统范围的事件和机器信息，只保留在私有构建目录。不要把其他程序的事件当成应用事件。用 tracerpt 解析，另可在安装 Windows Performance Toolkit 的机器查看 ETL。

```powershell
python -B tools/gpu_power.py <ANGLE目录> 102017 --pairs 3 --idle 1.5
python -B tools/device_lifetime.py <effect_matrix.exe> 92382 102017 --rounds 5 --progressive
```

探针在 D3D11CreateDevice 前后写入同一时钟域的 ETW 标记，逐次启动独立进程。Windows 10 build 19045 上，RTX 3060 Laptop 在空闲 1.5 秒后的三次创建耗时 1424、763、923 ms，均出现 DxgKrnl 237 号 DpiRequestDevicePowerIrp（DevicePowerState=1，即 D0）。立即重建为 240、235、248 ms，均无该 IRP。两组都有 236 号 DpiRequestDevicePowerState。标记间隔与独立计时相差不超过 33 微秒，ETW 丢失计数为零。适配器句柄仅在同次采集内编号，未直接映射到 LUID。这支持唤醒与慢创建相关，不能证明 D3cold、实际功耗或驱动内部各阶段耗时。空闲间隔只用于诊断，运行时不据此延时或人为保持显卡繁忙。

在软件主窗口后创建的子窗口可显式调用 `set_progressive_start(true)`。没有活动设备、保活租约或待启动 GPU 窗口时，事件线程把准备交给后台，软件帧仍可处理输入。后台先完成时，保留租约到第一帧软件呈现成功，再请求一次硬件重绘。共享纹理仍等待硬件。已保活的匹配设备直接复用，窗口各自创建上下文。连续打开同适配器窗口时可对即将关闭的场景设置有限的 `set_angle_retention`，默认仍为零。非连续任务不建议长时间占用独显。

五轮交替实窗中位数（毫秒），首窗比较直接启动与渐进启动，第二窗比较立即释放与保活 5 秒。窗口间隔 20 ms，使用同一适配器的程序缓存。渐进首屏为软件帧。两次硬件呈现由不同窗口上下文完成，保活组只创建一次显示设备。

| 设备 | 首窗直接 GPU | 首窗渐进可见 | 渐进 GPU 接管 | 第二窗释放后 GPU | 第二窗复用 GPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Intel UHD | 115.5 | 54.8 | 107.2 | 112.3 | 46.0 |
| RTX 3060 Laptop | 996.0 | 52.9 | 384.6 | 270.6 | 40.5 |

三轮 Settings 应用门禁通过。首次实现中 Intel 渐进首帧中位数 111.0 ms，高于 100 ms。调整后台先完成的交接后，Intel / RTX 首屏 84.6 / 89.9 ms，GPU 就绪 133.1 / 533.0 ms。常规 GPU 首屏 130.9 / 879.6 ms，桌面软件 69.0 ms。浏览器软件 / WebGL2 启动 211.8 / 185.9 ms。设备初始电源状态不受控，不能从这些样本推断驱动本身加速。

独立离屏门禁仍失败。Intel / RTX 磁盘命中初始化 42.36 / 250.82 ms，超过 30 ms。首次绘制 182.17 / 207.69 ms，RTX 超过 200 ms。Intel 稳态 1.858 ms 高于 P7 P90 1.811 ms。未更改门禁。
