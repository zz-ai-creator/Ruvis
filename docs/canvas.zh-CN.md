# Canvas2D 即时绘图

[文档索引](README.zh-CN.md) · [English](canvas.md) · [Rust 接口](../crates/ruvis/src/ui/canvas.rs) · [测试](../crates/ruvis/tests/canvas.rs)

`ui::Canvas2D` 适合在位图上逐笔绘制草图、图表或生成纹理。启用 `ui` 特性，检查 `canvas2d` 能力版本 4。默认核心保持零依赖。绘图上下文拥有像素缓冲区，无需窗口和事件循环。

## 绘制并显示

下面的示例以 2× 分辨率为 160 × 72 的逻辑区域创建 320 × 144 位图。把结果交给 `Visual::Picture`，为节点指定对应的逻辑尺寸。显示比例变化时按新的物理尺寸重绘。

```rust
use ruvis::ui::{Canvas2D, canvas::{Brush, FillRule, Gradient}};

fn panel() -> Result<ruvis::ui::Image, ruvis::ui::Error> {
    let mut c = Canvas2D::new(320, 144)?;
    c.scale(2., 2.);
    c.save();
    c.round_rect([4., 4., 152., 64.], [12.; 4])?;
    c.clip(FillRule::Winding);
    let mut g = Gradient::linear([4., 4.], [156., 68.]);
    g.add_stop(0., [15, 54, 100, 255])?;
    g.add_stop(1., [0, 125, 120, 255])?;
    c.state.fill = Brush::Gradient(g);
    c.fill_rect([0., 0., 160., 72.]);
    c.state.font.size = 18.;
    c.state.fill = Brush::Solid([255; 4]);
    c.fill_text("Overview", [16., 42.]);
    c.restore();
    Ok(c.finish())
}
```

`snapshot()` 复制像素，保留可继续编辑的画布。`finish()` 移交像素所有权。两者都生成独立图像，后续编辑需主动替换场景中的图片。同一画布内复制时，先取得快照再调用 `draw_image`。

## 选择绘图模式

| 关注点 | Canvas2D | [Drawing](drawing.zh-CN.md) |
| --- | --- | --- |
| 持久数据 | 预乘 RGBA8 位图 | 带标识的图形与空间索引 |
| 修改方式 | 顺序执行命令，重绘或覆盖像素 | 替换局部图形，更新受影响的视口瓦片 |
| 几何 | 当前路径、可复用路径和状态栈 | 对象矩阵、裁剪和相机 |
| 选择 | 在物理坐标中检测路径或描边 | 在世界坐标中查询对象 |
| 呈现 | 复制或移交单张图片 | 同步专用场景容器 |

两种模式共享路径数据、填充规则、仿射矩阵、Porter–Duff 运算、混合模式和有序效果。对照时要统一分辨率、初始背景和隔离范围。画布按单次绘制隔离，保留模式将一个图形内的所有部件作为一组。直接传递 tiny-skia 画笔时仍可使用轻量的 `resources::Canvas`。

## 接入顺序

1. **几何和状态。** 建立坐标系，绘制路径，保存状态，裁剪并恢复。用非对称图形核对旋转和非均匀缩放，验证空裁剪区域不产生绘制。
2. **画笔和资源。** 接入渐变、平铺图案、虚线和文字。加入效果前先核对图片源裁切、重复方式、字体选择和墨迹边界。
3. **合成和像素访问。** 在已有内容上测试透明源，再添加滤镜与阴影。呈现前校验像素，随后比较同一位图在不同渲染后端的输出。

### 坐标与路径生命周期

矩形使用 `[x, y, width, height]`，点使用 `[x, y]`，角度使用弧度。纵轴向下，正角度顺时针旋转。变换在用户空间依次拼接，直接给 `state.transform` 赋值可替换整个矩阵。当前路径在每条命令执行时记录变换后的坐标，描边画笔使用描边时的矩阵。`fill_path`、`stroke_path` 和 `clip_path` 接收用户坐标中的可复用路径。`current_path()` 返回物理坐标中的路径，直接重放时应使用单位矩阵。

`save` 保存画笔、线型、变换、滤镜、字体及共享裁剪区域。空栈上的 `restore` 无操作。当前路径和已有像素独立于状态栈。`begin_path` 清空当前路径，`reset` 清空像素、路径、栈和样式。裁剪在物理空间中求交。`clear_rect` 遵循变换和裁剪，跳过画笔和效果。

可用直线、二次和三次贝塞尔曲线、相切圆弧、圆弧、椭圆和圆角矩形构造路径。圆弧和椭圆使用三次曲线近似。圆角按左上角起顺时针排列。`state.line` 控制端帽、连接和斜接限制。奇数长度的虚线数组自动重复一次，全零数组恢复实线。路径命中遵循矢量几何限制，与画笔、裁剪无关。

### 画笔、图片与文字

纯色和渐变色标使用非预乘 RGBA8。渐变将物理像素中心映射回当前用户空间，支持线性、双圆径向和锥形渐变，允许重复位置形成硬边。图案包含图像、双轴或单轴重复方式以及独立的变换，也可关闭重复。位图按预乘通道双线性采样，关闭 `state.smoothing` 后使用最近邻。SVG 按固有尺寸光栅化。`draw_image_at` 使用自然尺寸。`draw_image` 接受可选源矩形，按比例映射实际可见区域。

Parley 负责单行整形。可选择系统字体，也可在测量前用 `register_font` 给画布注册字体数据，浏览器中尤其需要注意这一点。`measure_text` 返回文字前进宽度、上升部、下降部和相对锚点的可选墨迹边界。支持左、中、右对齐以及顶部、中部、字母和底部基线。填充和描边使用 Swash 提供的未微调字形轮廓。纯位图字形没有可用轮廓。结果可能与原生编辑器的 LCD 文字和浏览器的字体匹配存在差异。

使用 `text_path(value, at)` 可按当前字体和锚点取得未变换的文字轮廓。通过 `Vector::path` 和 `Graphic::new` 可将其作为 Drawing 的保留对象。文字或字体变化时重新生成轮廓。

Canvas2D 默认绘制矢量轮廓。设置 `canvas.state.text_masks = true` 后，纯平移下的不透明纯色文字可复用字形缓存。填充和描边分别缓存未微调字形，缓存键包含字体实例、字号、字形和水平四分之一像素相位。CPU 生成覆盖率并按墨迹边界打包成图像，加速画布可上传纹理并在 GPU 合成。字形光栅化仍由 CPU 完成。普通路径记录器保留矢量轮廓。超过 256 个字形、字号超过 96 像素、墨迹矩形超过 262,144 像素、虚线或不支持的描边均回到轮廓路径。此选项随画布状态保存、恢复和重置。扩展浏览器测试分别对照两条路径。

### 合成与资源边界

普通纯色源覆盖直接绘制。其他操作先生成覆盖率，再采样画笔，应用全局透明度，依次运行滤镜，将阴影置于源内容后方，再把整组结果合成到裁剪区域。`BlendMode::Source` 对应 copy，`Plus` 对应 lighter。图形外的透明像素也参与合成，因此 copy 可能清除裁剪区内的其他像素。混合枚举覆盖 Canvas 2D 的 26 种合成操作。

`canvas::filters` 提供亮度、对比度、灰度、色相旋转、反色、透明度、饱和度和褐色效果。`Effect` 还可传入非预乘颜色矩阵、模糊和投影。空间效果以物理像素为单位，阴影偏移取整。按半径指定的模糊沿每个轴执行三次盒式滤波。`Effect::GaussianBlur(sigma)` 在标准差不超过 16 个物理像素时使用可分离卷积，超过后采用盒式近似。画布阴影的标准差为模糊值的一半。每层投影取前一层输出的透明度。超出 0–4096 的半径会跳过。画布外源区域每边最多扩展 2048 像素，扩展后超过 3200 万像素时取消扩展，大范围效果可能在边缘截断。

需要 CSS 的离散通道转换时，可用 `canvas::filters::css` 设置对比度、亮度、反色和透明度。浮点颜色矩阵的取整结果可能不同。渐变默认关闭抖动，调用 `Gradient::set_dither(true)` 可按画布像素坐标启用有序抖动。

简单纯色填充可对相似变换下的整圆、旋转矩形和以弦闭合的单段二次曲线计算解析覆盖率。复合路径使用通用光栅化。构建浏览器测试示例后，运行 `python tools/canvas/test.py <chrome> --extended` 可增加旋转角度、圆半径、阴影宽度和高斯核的覆盖范围。报告分别列出软件及 WebGL2 与浏览器参考图的差异。

文字报告单独记录排版宽度、填充和描边的 RGB 差异。要隔离浏览器文字光栅化路径，在 Playwright 环境中安装 FontTools，构建示例后运行 `python tools/canvas/glyphs.py <chrome>`。每个样本通过浏览器文字 API 和独立提取的相同光学字号的 Inter 轮廓绘制一个字形。`glyphs.json` 以默认文字为基准，记录默认路径、频繁读回模式的文字及路径三者的 alpha 绝对差总和。频繁读回提示不能证明实际使用了哪种设备。该诊断不替换原始参考图。

`get_image_data` 和 `put_image_data` 按从上到下的非预乘 RGBA8 读写，不受绘图状态影响。越界读取返回透明黑，越界写入丢弃。低透明度颜色在预乘转换时可能有舍入误差。单张位图或单次传输允许 1 到 3200 万像素。每个 RGBA 图层每像素占 4 字节，裁剪蒙版每像素占 1 字节，滤镜另需临时空间。保存在栈中的裁剪会持续持有对应蒙版。

## 验证与后端边界

运行 `cargo test --locked -p ruvis --features ui --test canvas`。跨模式测试对变换、裁剪、模糊和阴影组合后的预乘像素逐字节比较。Windows 上准备好 ANGLE 并将 `RUVIS_TEST_LUID` 设为目标适配器的十进制 LUID 后，运行 `cargo test --locked -p ruvis --features desktop,gles --test canvas canvas_angle -- --ignored --nocapture`。测试要求指定硬件，拒绝回退，在三档缩放下比较整幅 RGB 图像。

使用 `Canvas2D::recording` 与 `sync` 可让兼容路径直接交给场景后端。普通 `new`、`snapshot` 和 `finish` 使用软件位图。浏览器 DOM 绑定和 JavaScript CanvasRenderingContext2D 完整兼容性不在此 Rust 接口范围内。详见[绘制模式和渲染后端](path-submission.zh-CN.md)。

## 资源生命周期与诊断

重复绘制时可克隆同一个不可变的 `Image`。同一加速程序中的图片和图案按来源共享一份像素数据，裁切、变换、重复方式和采样仍由各次操作独立指定。像素相同但独立创建的图片不会合并。程序变化后可能重新上传数据。

录制画布对符合条件的整数纯色矩形源覆盖操作，缓存最近一个不超过 4,096 像素的读取区域。含滤镜、阴影或非局部合成的复杂读取会重放到不可变的完整快照。程序编译失败时，重复提交也会复用快照。修改像素会使两类缓存失效。即时画布直接读取底图。上述读取均不触发 GPU 帧缓冲回读。

上下文各保留一个覆盖率遮罩、绘制图层和裁剪前副本，每个最多 8,388,608 像素。更大的临时缓冲用后释放。调用 `release_buffers()` 可释放读取和临时缓存，保留画面、绘制状态、待执行指令和已经返回的快照。

同步后调用 `Canvas2D::stats()` 可查看当前回退原因及程序大小。`shared_image_bytes` 为当前程序免于重复打包的原始图片字节。快照、命中、重放和临时缓冲计数跨重置累加。`buffer_bytes` 只统计新建快照、局部读取和临时缓冲的容量，不包含初始底图、返回的 RGBA、分配器开销及底层库内部申请。渲染器每帧的 `Stats::gpu_canvas_upload_bytes` 是 `gpu_upload_bytes` 中属于画布程序的部分，不包含位图回退。通过 `cargo test -p ruvis --features ui --test canvas_resources` 验证重放和资源行为。

## GPU 隔离绘制

调用 `Canvas2D::accelerated(w, h)`，用 `sync(&mut scene, leaf)` 同步到明确指定尺寸的叶节点。物理尺寸应与画布一致，跨帧保留渲染器。`CanvasSubmission::Paths` 表示已经提交几何数据，软件后端也能重放。确认硬件加速时还要检查实际渲染器、`gpu_paths`、`gpu_layer_bytes` 和回退标志。

纯色源覆盖复用紧凑路径管线。移动或删除缓存路径时，旧位置和新位置都失效。隔离批次发生变化时整个叶节点失效。连续同步未修改的批次会复用已编译的数据和图集键。第一次高级绘制按需编译独立片元程序，驱动冷编译可能需要数秒，应与稳态绘制分开计量。

着色器从透明黑开始按顺序计算，再把结果合成到场景上。支持线性、径向和锥形渐变、位图图案、图片裁切、最近邻与双线性采样、裁剪交集、局部清除、全局透明度、Porter-Duff 和艺术混合、颜色矩阵、模糊与阴影。CPU 负责路径展平、描边扩展、文字轮廓与软件重放遮罩。GPU 逐片元计算覆盖和着色。源位图随变更的批次重新上传，频繁更新大图时应避免这条路径。

| 资源 | 直接绘制的上限 |
| --- | --- |
| 操作与序列化数据 | 64 个操作，共 2 MiB |
| 路径和裁剪 | 单条路径 1024 条非水平边，每个操作 8 条裁剪路径 |
| 画笔 | 128 个渐变停点，单张位图 1 MiB |
| 效果 | 8 个滤镜，至多一个放在末尾的空间效果，半径最多 4 个物理像素，源路径最多 32 条边 |

超限批次、SVG 画笔和像素写入使用软件位图，检查 `CanvasSubmission::Bitmap`。重置或无裁剪完整清空画布可恢复记录。驱动失败返回渲染错误。像素查询和导出走软件重放，边缘覆盖可能与硬件不同。

## 离屏绘制和传输

原生平台用 `canvas::FrameWorker::new([w,h], wake)` 创建后台线程。每次 `submit(sequence, job)` 从透明黑独立绘制，返回被替换的待执行序号。正在执行的任务可以完成，新结果会覆盖未取走的旧结果。唤醒回调应尽快返回。宿主线程调用 `take()`，核对序号后再安装图片。`join()` 放弃待执行任务并等待当前任务结束。

`Canvas2D::encode`、`Image::encode_bitmap` 和 `drawing::Export::encode` 共用 `canvas::Encoding`。PNG 与无损 WebP 保留透明度。JPEG 需要指定 1–100 的质量和 RGB 底色。编码在调用线程同步执行，可将快照交给后台线程编码。

读取桌面实际帧缓冲时，渲染后调用 `AngleRenderer::request_readback()`，随后在所属线程逐帧调用 `poll_readback()`。同时只允许一笔传输。零等待查询同步栅栏，未完成返回 `None`。即使窗口改变大小，结果也保留请求时的尺寸与自上而下的 RGBA8。请求返回的字节量与同步帧统计分开核算。完成后的映射和复制仍有 CPU 成本。

[浏览器工作线程示例](../tools/canvas/worker.js) 独占转移的 OffscreenCanvas 和独立 WASM 实例。WebGL2 宿主显式读回时使用像素缓冲区、栅栏与异步轮询。普通呈现不读回。浏览器需支持模块工作线程、画布转移和相应上下文。无法创建 WebGL2 时 GPU 测试直接失败。

## 复现对照

安装 WASM 目标、Pillow、Playwright 和 Chrome 后，在仓库根目录运行[英文版命令](canvas.md#reproduce-the-comparisons)。原生传输测试还需设置 `RUVIS_TEST_LUID`，提供 ANGLE 运行库并用 `gles` 特性运行默认忽略的 `accelerated` 用例。

对照矩阵向浏览器 Canvas2D 和两个工作线程发送相同指令。每项重复绘制五次参考图，在白底上比较 RGB，任一像素不同即失败。原图、差异图与通道峰值保存在 `$CARGO_TARGET_DIR/canvas/results`，默认目录为 `target/canvas/results`。曲线覆盖、字形轮廓、渐变量化和滤镜卷积核都可能造成差异。

动态图表在相同渲染器上每版至少执行三轮，各轮预热 30 帧后采集 180 次更新。门禁比较各轮 P95 提交耗时的中位数，默认最多增加 20%，WASM 内存和预热后的图集上传量均不允许增加。提交耗时不包含 GPU 完成等待。

## Drawing 与 Canvas2D 回归

在相同的 Cargo 目标目录下先运行 `python -B tools/canvas/build.py`，再运行 `python -B tools/canvas/test.py <chrome> --extended --strikes --drawing`。测试在 96 × 64 白底上逐像素对比 RGB，每组 Chrome 基准连续采集五次并检查稳定性。Drawing 使用 `Graphic` 和 `Drawing::sync_paths` 独立回放支持的命令。报告分别列出排除原因、GPU 路径提交和由 WebGL2 合成的软件图层。后者只验证最终显示结果。

Drawing 第 3 版和 Canvas2D 第 5 版将 `Effect::Shadow` 从多次盒式模糊改为高斯阴影，标准差等于模糊宽度的一半。单个不透明轴对齐矩形的首个阴影可以直接积分计算覆盖率。`Effect::Blur` 仍使用三次盒式模糊。

## 五端透明 RGBA 回归

~~~sh
python -B tools/canvas/build.py
python -B tools/canvas/test.py <chrome> --rgba
~~~

独立的 RGBA 测试保留原有 197 组场景，另将 16 组场景分别按 100%、125%、150%、200% 设备缩放运行。新场景尺寸为 288 × 144 CSS 像素，覆盖透明背景、半透明合成、复杂轮廓、嵌套变换和跨图块绘制。Chrome 与 Ruvis 使用相同的设备像素尺寸。

完整的 `--rgba` 测试还会运行 两批各 300 个固定种子生成的独立样本，分布在 12 类场景和四档缩放下，每条渲染路径共 861 组对照。可用 `--random` 单独运行两批共 600 组随机样本。生成器在绘制前校验输入摘要。自交三次曲线需单独核对透明度，白底 RGB 一致不能证明覆盖率相同。

两批样本分别从 `ruvis-holdout-v1` 和 `ruvis-holdout-v2` 按场景名称独立派生随机种子。每批每类 25 组，每档缩放 75 组，画布为 160 × 96 CSS 像素。报告中的 `fixtureSha256` 和 `secondFixtureSha256` 分别对应 `inputs.json` 和 `inputs-v2.json`。绘制前校验两批摘要和全部 600 组命令的唯一性。测试要求两条 WebGL2 路径均提交绘制，并检查 Drawing 未上传软件位图图块。

第一批样本修复前首次测量使用 Chrome 159.0.8154.59 和 Intel UHD 0x9A60 的 ANGLE D3D11。300 组中有 273 组五端完全一致。两个软件端各差 8,298 个像素，两个 WebGL2 端各差 7,765 个像素。同一环境下，第二批 300 组的首轮对比有 296 组五端完全一致。两组三次曲线共差 3 个透明度采样点。Drawing 软件端还在变换矩形及与导出图块边界相切的圆形上共差 57 个透明度采样点。后续复测衡量回归情况。若要再次独立评估泛化能力，应另建种子版本并保留现有样本。

以 Chrome getImageData 为基准，分别测试 Canvas2D 和 Drawing 的软件与 WebGL2 后端。软件端直接读取预乘像素或通过 Drawing 导出，WebGL2 使用透明清屏的离屏 RGBA8 目标。Worker 通过浏览器读回转换为直通 RGBA，并验证转回预乘格式后每个字节均与原始数据一致。构建目录下的 canvas/rgba-results 保存 PNG、差异掩码和 report.json。vsCanvas 表示同后端 Drawing 与 Canvas2D 的差异像素数。任一通道与 Chrome 不同即判失败。白底 RGB 测试独立运行。

### 三角形插值精度

公共绘制层根据设备空间轮廓生成抗锯齿边带，参考 Skia 的 [GrAATriangulator](https://github.com/google/skia/blob/main/src/gpu/ganesh/geometry/GrAATriangulator.cpp)、[GrTriangulator](https://github.com/google/skia/blob/main/src/gpu/ganesh/geometry/GrTriangulator.cpp)、[QuadPerEdgeAA](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/QuadPerEdgeAA.cpp)、[StrokeRectOp](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/StrokeRectOp.cpp) 与 [GrOvalOpFactory](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/GrOvalOpFactory.cpp)。未覆盖的轮廓继续使用原有绕数绘制路径。软件与 GPU 共用插值权重平面。

归一化行列式倒数使用 Intel UHD 0x9A60 D3D11 光栅器的实测模型。独立 WebGL2 程序通过改变三角形几何属性，在 4096 个均匀网格点测量倒数，不读取场景或基准图片。每个区间用二次多项式最小化最大误差，共 256 个区间。各平台使用同一份固定参数，其他显卡、驱动和未覆盖几何形状仍可能存在差异。在参考机器上使用 NumPy 和 Playwright 运行下列独立命令，即可将输出与 crates/ruvis/src/ui/primitives/reciprocal.rs 比对。

~~~sh
python -B tools/canvas/reciprocal.py <chrome> target/check-table.rs
~~~
