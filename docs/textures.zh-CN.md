# 纹理槽位所有权与同步协议

[文档导航](README.zh-CN.md) · [English](textures.md)

## 纹理消费协议 v1

可选特性 `texture` 独立提供 `ruvis::texture`，无需启用 UI、图形后端或平台导入器。调用方在交接前负责注册资源并验证生产端序号。渲染线程为每个源的每个代次建立独立的 `Consumer`。三个槽位各容纳一个已接受的使用权。拒收后由调用方负责清理。

仅对最新可见帧传入 `copy = true`。接受更新序号后，之前等待复制的帧全部转为只回收，即使新帧处于隐藏状态。被替换的帧以 `copy = false` 交接。没有新提交而可见性发生变化时调用 `supersede`。每次 `poll` 对每个待处理槽位执行一次非阻塞尝试。返回 true 时另行调度。尝试上限包含首次尝试。若宿主还限制实际等待时长，到期应关闭该代次。

成功取得同步权后必须释放，跳帧和复制失败时也一样。`Copied` 表示私有复制已提交且共享槽位已释放，`Superseded` 表示未复制就已释放。两者都要求生产者再次取得同步权才能写入。`Retired` 禁止在本代次复用该槽位。卸载或设备丢失时，在丢弃消费端前调用 `close` 结清剩余使用权。设备丢失还需要使后端资源失效，重新注册使用新代次。

运行 `cargo test -p ruvis --no-default-features --features texture --test texture` 验证模拟同步和逐帧核账。

## 与场景集成的边界

调用方提供 `SyncBackend`，自行管理资源、排程和同步。Ruvis 不提供共享纹理导入，也不会把 `Consumer` 绑定到场景。将外部像素作为非预乘 RGBA8 提交到位图表面。Windows 上需要独立呈现时可使用原生子窗口。

[外部窗口与位图表面](surfaces.zh-CN.md) · [Skia GPU](skia-gpu.zh-CN.md)
