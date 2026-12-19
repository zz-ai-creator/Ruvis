# 共享纹理与同步

[文档导航](README.zh-CN.md) · [English](textures.md)

## 纹理消费协议 v1

可选特性 `texture` 提供 `ruvis::texture`，不启用 UI、GLES 或平台导入器。调用方在交接前负责注册资源并验证生产端序号。渲染线程为每个源的每个代次建立独立的 `Consumer`。三个槽位各容纳一个已接受的使用权。拒收后由调用方负责清理。

仅对最新可见帧传入 `copy = true`。接受更新序号后，之前等待复制的帧全部转为只回收，即使新帧处于隐藏状态。被替换的帧以 `copy = false` 交接。没有新提交而可见性发生变化时调用 `supersede`。每次 `poll` 对每个待处理槽位执行一次非阻塞尝试。返回 true 时另行调度。尝试上限包含首次尝试。若宿主还限制实际等待时长，到期应关闭该代次。

成功取得同步权后必须释放，跳帧和复制失败时也一样。`Copied` 表示私有复制已提交且共享槽位已释放，`Superseded` 表示未复制就已释放。两者都要求生产者再次取得同步权才能写入。`Retired` 禁止在本代次复用该槽位。卸载或设备丢失时，在丢弃消费端前调用 `close` 结清剩余使用权。设备丢失还需要使后端资源失效，重新注册使用新代次。

运行 `cargo test -p ruvis --no-default-features --features texture --test texture` 验证模拟同步和逐帧核账。

## Windows D3D11 纹理呈现

显式启用 `texture-d3d11` 会启用消费协议和 GLES，单独启用 GLES 不包含纹理导入。Windows 上使用 `Scene::prefer_angle(true)` 选择 ANGLE，可用 `set_angle_adapter` 指定适配器 LUID。变换内容使用空白叶节点。绑定纹理后要求硬件渲染，软件渲染将返回错误。诊断接口 `render_angle` 每次调用都新建上下文并回读像素。

通过 `Scene::set_surface_texture` 绑定 `TextureSurface::new(callback)`。每次请求绘制时，即使没有脏区，回调也会收到临时的 `TextureContext`。不要在回调中阻塞或切换图形上下文。

1. `generation()` 改变时退役旧使用权，重新注册资源。`device()` 返回实际硬件 LUID。`register(slot, owned_handle, size)` 接管复制的 NT 句柄。每代最多三个同尺寸槽，总计不超过 256 MiB。单纹理每轴最多 16,384，最多 3,200 万像素。使用默认资源、单层单采样单级、RGBA8 UNORM、左上原点、非预乘透明度、NT 共享及键控互斥。注册尺寸默认用作固有尺寸，可显式覆盖。
2. 生产者取得键 0、绘制并释放到键 1，然后发布递增序号并唤醒窗口。`D3d11Producer` 提供 CPU 上传辅助接口，`write` 尝试立即取得同步权。仅在拒收后调用 `reclaim`。硬件生产者可直接共享自己的渲染目标。
3. 在渲染线程调用 `accept(frame, copy)`，拒收时由原所有者清理。调用 `poll` 处理已接受帧，若仍有待处理项则另行唤醒。每槽最多尝试四次。隐藏时也需要同步回收。复制帧只需一次 GPU 私有复制，之后采样和重绘不再占用共享槽位。
4. 使用 `set_surface_texture(node, None)` 解绑。回调销毁或代次变化时，宿主需退役剩余使用权。GPU 对象在驱动下次活跃绘制或上下文销毁时释放。切换窗口、位图或纹理会替换旧绑定。

着色器在物理内容框内采样，并在双三次过滤前预乘颜色。分数缩放时浮点计算可能与 CPU 相差一个通道级别。旋转时 GPU 直接反向采样，位图路径再次过滤中间栅格。暂不支持任意控件子树变换。完成复制不代表已显示。

独立的 [Windows 基准](../tools/texture-bench/README.md) 在同一生产者上比较共享纹理和暂存回读。硬件验证时将 `RUVIS_TEST_LUID` 和 `RUVIS_OTHER_LUID` 设为两个不同的十进制硬件 LUID，提供 ANGLE 库，运行 `cargo test -p ruvis --features texture-d3d11 --test texture_d3d11 -- --ignored --nocapture --test-threads=1`。交换适配器后再运行一次。原始差异统计和行为断言应分别检查。

[外部窗口与位图表面](surfaces.zh-CN.md) · [Windows GLES 与 ANGLE D3D11](gles.zh-CN.md)
