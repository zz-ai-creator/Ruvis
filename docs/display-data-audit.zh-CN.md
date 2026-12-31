# 原生展示、数据所有权与字体底座审计

本轮实现更新。应用通过 Typeface::from_bytes 移交 Vec<u8>，索引固定为 0。Scene（可动态注册和撤销）、Canvas2D、Drawing 和 DocumentFonts 可分别注册共享句柄，各自维护别名与字体集合。字体集合变更时 Scene 丢弃待完成的预热结果。Inter Variable 的正文和编辑器命中 Text，Canvas 的光学尺寸可选到 Display。只在相同轴设置下比较度量。Scene 按别名和字体身份撤销，同时清理字体、保留绘制、布局和编辑器缓存。下文保留实现前的审计基线。

适用 `standard-api` 的 `3b02d29cf0c031ddc13fd299b2c531d270d6070c`，对应 Ruvue `85e3d504`。只读核对与临时实验，不改变公开能力。遵循[渲染策略](rendering-policy.md)。Windows x64，desktop feature，Skia Safe 0.157.0，debug。Ruvue 内置的 crates/ruvis/src 与本树对应路径各 116 个 Rust 文件，按路径逐一统一 CRLF 为 LF 后内容相同。不推断其他依赖、编译参数或二进制相同。

## 职责与排除项

| 原生域 | 可复用的实际能力 | 上层不得据此推断 |
|---|---|---|
| ui、layout、paint、style | Scene、Handle、布局盒、滚动与裁剪、字形度量、损伤和绘制。布局优先用 Taffy，绘制和字形优先用 Skia | DOM 对象身份、CSS 级联、同步布局及标准事件由 Ruvue 决定 |
| edit、selection、route、accessibility | 聚焦编辑、选区、输入法、输入、可访问性和必要的剪切复制粘贴 | 不暴露任意跨应用读写或管理系统剪贴板的标准服务 |
| desktop | 窗口命令、事件、关闭决策、显示器快照。文件选择仅限系统界面与选择结果 | 不提供 Node 或 Electron 运行时。业务 I/O、网络、全局服务和进程控制由应用完成 |
| canvas、drawing、surface、texture、GPU、grid | 绘制、资源持有、嵌入显示、可见列表、呈现与释放 | 不把图形资源、系统设备或诊断逐个映射成 Web 对象 |
| media、authoring | 可选的[动图帧解码](../crates/ruvis/src/ui/media.rs)与独立排版工具 | 不是音视频播放器。暂缓 video、audio、采集与编解码管线。印刷、PDF 等既有专用输出不进入 Lite |

[MonitorInfo](../crates/ruvis/src/desktop/windows/events.rs) 给出物理原点、物理尺寸、比例、可选名称和主屏标记。快照索引不可跨热插拔充当稳定 id。不能由屏幕尺寸猜工作区，也不能按一个比例换算整个虚拟桌面。保留原生坐标，跨屏转换和支持声明归上层。

## SA6 数据流

以下“共享”仅描述观察到的边界。后端未观察到的分配、纹理上传和驱动复制均为未测。

| 路径 | 数据动作 | 失效和边界 |
|---|---|---|
| [SurfaceBitmap](../crates/ruvis/src/ui/surface.rs) rgba8 | 消费 Vec，转换后 Pixmap::from_vec 接管。借用的 from_rgba8 走复制入口 | [premultiply](../crates/ruvis/src/ui/skia_cpu.rs) 每次分配至多 65536 字节临时区。Skia 每块写临时区，再 copy_from_slice 回原分配。当帧超过 64 KiB 时没有第二个同尺寸临时区，小帧临时区与帧等大。所有字节都被回写 |
| Image → Skia | shared_bitmap 用 SharedBitmap 持有 Image，Data::new_with_owner 延长寿命。bitmap 对借用的可变像素用 Data::new_copy | 录制可跨源对象修改存活，只有所有权和不可变性可证明时才能去掉快照 |
| [Canvas2D](../crates/ruvis/src/ui/canvas.rs) 像素 | get_image_data 分配目标 Vec，读回直通 RGBA。put_image_data 借用切片写入画布，必要时将录制物化为位图 | 越界透明、独立可写结果和预乘转换需要单独计量。finish 可消费画布交出已有快照或底图 |
| [Canvas 同步](../crates/ruvis/src/ui/canvas/recording.rs) | 路径录制可直接提交向量。位图命中已提交目标且独占时，按变化矩形逐行复制。目标不再可独占时改用 snapshot | [首次生成快照](../crates/ruvis/src/ui/canvas/resources.rs) 克隆像素，可复用未失效快照。未知目标可能先比较全图。跨变换、布局变脏、共享快照等不保证局部提交 |
| 文本注册 | [FontContext::register](../crates/ruvis/src/ui/text.rs) 将字节所有权交给 Skia Data，字体索引为 0。每次追加后重建 provider，克隆现有 Typeface 句柄并清缓存 | 同一上下文连续注册 n 次会遍历 n(n+1)/2 个条目。句柄克隆次数不等于字体文件复制次数。未见按单个注册撤销的公开路径 |

1920 × 1080 × 4 = 8,294,400 字节。按当前 Surface 代码，单帧回写 127 个块，合计 8,294,400 字节。此为静态计算，不是下面的 Canvas 计数。

### 实测 Canvas → Scene

使用现有 `ui::canvas::recording::canvas_scene_benchmark`，设置 `CANVAS_WIDTH=1920`，`CANVAS_MODE` 依次为 local、corners、full。各运行一次，每组 14 帧，前 3 帧预热，后 11 帧逐帧断言计数。像素仅校验采样点 (5,5)，不属于全图像素等价验收。表内耗时为独立中位数，单位 µs。

| 更新 | 绘制 | sync | render | 总计 | 每帧 ROW_BYTES | 新快照 |
|---|---:|---:|---:|---:|---:|---:|
| 16×16 | 4.9 | 5.6 | 30.5 | 40.4 | 1,024 | 0 |
| 对角两块 16×16 | 5.5 | 6.3 | 26.0 | 38.3 | 2,048 | 0 |
| 全屏 | 767.2 | 1,062 | 7,990 | 9,992 | 8,294,400 | 0 |

ROW_BYTES 只统计 sync_bitmap 的逐行写入。三组采样帧的 buffer_bytes 增量都为 0，不等于整个进程没有分配。实验只覆盖软件画布、稳定布局、未外持快照的对应场景。没有测量窗口交换链、GPU、Ruvue Worker 或进程峰值。全屏写入优先查实际绘制与损伤，不能从零快照推导零复制。

## SA7 字体底座

| 持有者 | 注册条件 | 结论 |
|---|---|---|
| Scene 正文与编辑器 | [register_web_font](../crates/ruvis/src/ui/text.rs) 限 wasm32。桌面 Scene 持有独立 paint::Fonts，[编辑器](../crates/ruvis/src/ui/edit.rs) 复用节点字体族 | 桌面可指定字体族，但当前未找到把应用字体字节交给正文上下文的公开入口 |
| [Canvas2D](../crates/ruvis/src/ui/canvas/lettering.rs) | register_font 初始化本画布的 FontSystem | 可以影响本画布测量，不自动影响 Scene 或其他画布 |
| [Drawing](../crates/ruvis/src/ui/drawing/paint_ops.rs) | 已存在文本绘制项时拒绝注册，以免轮廓和选择边界过期 | 可注册后创建文本项。动态改字体必须解决索引与既有内容失效 |
| [authoring::DocumentFonts](../crates/ruvis/src/ui/authoring/document.rs) | 独立 authoring feature 与独立 FontContext。desktop 不自动包含该特性 | 不能代替普通 Scene，也不应为字体额外创建第二套文档树 |

[SVG 资源解析](../crates/ruvis/src/ui/svg_image.rs) 另有独立路径。load_typeface 返回 None，font_mgr 新建 Skia FontMgr，不能推定继承应用字体。后续若纳入，须另测 SVG 字体命中与资源隔离。

### 隔离探针

使用仓库 `tools/settings/InterVariable.ttf`（879708 字节，SHA-256 `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf`）。下列临时程序从仓库根目录运行，使用同一 desktop 构建。探针保留原始 Vec，分别为 Canvas 和 Drawing 调用 bytes.clone()。两次显式复制共 1,759,416 字节，不含初始读入、Skia 解码与内部缓存。该计数仅代表探针，不是原生注册函数的必然成本。

~~~rust
use ruvis::ui::*;
const SAMPLE: &str="WWii AV office 123456789";
const FAMILY: &str="SA7-Private-3b02d29";
fn width() -> (f32,u64) {
    let mut s = Scene::new(900,80,1.).unwrap();
    let h=s.append(s.root(),Style::default(),Visual::Text(SAMPLE.into(),24.,400,Ink::Rgb(0))).unwrap();
    s.set_text_style(h,TextStyle{families:vec![FAMILY.into()],..Default::default()}).unwrap();
    let width=s.text_metrics(h,None).unwrap().width;
    s.render().unwrap();
    let hash=s.pixels().iter().fold(0u64,|n,p|n.wrapping_mul(31).wrapping_add(*p as u64));
    (width,hash)
}
fn main(){
    let bytes=std::fs::read("tools/settings/InterVariable.ttf").unwrap();
    let before=width();
    let mut c=Canvas2D::new(900,80).unwrap();
    c.state.font.families=vec![FAMILY.into()]; c.state.font.size=24.;
    let initial=c.measure_text(SAMPLE).width;
    assert!(c.register_font(FAMILY,vec![0;32]).is_err());
    c.register_font(FAMILY,bytes.clone()).unwrap();
    let after=c.measure_text(SAMPLE).width;
    let mut draw=Drawing::new();
    draw.register_font(FAMILY,bytes.clone()).unwrap();
    let drawn=draw.measure_text(&c.state.font,SAMPLE).unwrap().width;
    let other=width();
    println!("canvas={initial} after={after} drawing={drawn} scene={before:?} fresh_scene={other:?}");
    assert_ne!(after,initial);assert_eq!(before,other);
}
~~~

本机 Canvas 宽度 279.90234 → 289.85938，Drawing 289.85938。两个独立 Scene 在注册前后均为 279.90234，像素滚动校验值同为 13781063810227802665。损坏字节被拒绝。数值是单机观察，不能用作跨平台阈值。该实验证明两处注册没有自动改变新 Scene 的该样例输出，不能证明每个字形的实际来源，也没有测量编辑器或 authoring。

### 下一步最小原生需求

先验证能否让指定 Scene、编辑器、Canvas 和 Drawing 持有同一不可变字体资源，并在各自作用域选择可见集合。由 Ruvis 决定原生实现，不引入 CSS 或 Web 对象。优先验证一次解码、多处持有、撤销后旧帧安全、末个引用释放。覆盖同名不同字节、失败回滚、重挂载、回退、换行、基线、选区、字形缓存和局部损伤。未证明正文能命中之前，不开放上层文档字体能力。

### 复验

~~~sh
cargo test --offline --locked -p ruvis --features desktop --lib --test canvas_resources --test skia_replay
cargo test --offline --locked -p ruvis --features desktop --lib ui::canvas::recording::canvas_scene_benchmark -- --ignored --exact --nocapture
~~~

第二条命令须先按上文设置两项环境变量。第一条 275 通过、0 失败、4 忽略，其中画布基准另跑三组，文件选择和两个交互窗口检查未执行。GPU 专用检查未启用。
