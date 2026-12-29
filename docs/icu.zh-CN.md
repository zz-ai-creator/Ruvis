# Windows 界面语言包与文字排版数据

每个应用单独部署一个目录。参考 [Electron 的 Windows 发行清单](https://github.com/electron/electron/blob/main/script/zip_manifests/dist_zip.win.x64.manifest)，每种界面语言独立放在 `locales/` 中。应用按需读取自己的文案。Ruvis 核心只处理文字排版，不依赖应用语言目录或全局索引。

```text
Grid/
  grid.exe
  icudtl.dat
  locales/
    en-US.pak
    zh-CN.pak
    zh-TW.pak
```

## 界面翻译

Grid 默认打包简中、繁中和英文。用下列命令生成三语示例，并以简中或繁中启动。

```powershell
python -B tools/icu_build.py --manifest-path crates/ruvis/Cargo.toml --features desktop --example grid --dest target/grid-app
target/grid-app/grid.exe --lang=zh-CN
target/grid-app/grid.exe --lang=zh-TW
```

- **裁剪**时直接删除不需要的 `.pak`。也可在打包命令中指定 `--locales zh-CN,en-US` 并输出到新目录。工具仅替换所选文件，保留已有目录内未选择的语言。
- **新增或更新翻译**时，在 [Grid 的源文件目录](../crates/ruvis/examples/grid/locales) 新建或修改对应语言的 UTF-8 JSON，再单独生成该语言包。把文件放在应用旁的 `locales/` 下，重启后生效。无需编译 Rust 或更新其他语言包。
- **选择语言**时优先匹配 `--lang` 指定的文件，再尝试常见别名，例如 `zh-Hans` 对应 `zh-CN`，`zh-Hant` 对应 `zh-TW`。未指定或缺失时优先取 `en-US`，其次取按标签排序的第一个可用文件。未部署语言包时使用示例自身的英文文案，方便直接运行 Cargo。选中的包损坏会提示错误并退出，不预读其他语言包。

```powershell
python -B tools/locale_packs.py --source crates/ruvis/examples/grid/locales --dest target/grid-app/locales --locales zh-TW
```

文件名使用规范语言标签，例如 `zh-TW.json`。打包工具采用 [Chromium DataPack v5](https://github.com/chromium/chromium/blob/main/tools/grit/grit/format/data_pack.py) 的 UTF-8、无别名子集。各应用定义自己的数字资源 ID，不能直接拿 Electron 的翻译包替换。Grid 的四项依次是窗口标题、无障碍表格名、列标题和行标题，ID 固定为 1 至 4。每项非空，后两项应各有一个 `{n}`，单包最多 1 MiB。其他程序可用 `--locales-dir` 指定自己的 JSON 目录，并在应用层按自己的 ID 读取。普通 Cargo 构建不生成翻译包。

## 排版数据

Windows x64 的 `ui-core` 使用 Skia Paragraph，CPU 和 Vulkan 均读取本应用目录的 `icudtl.dat`。纯几何及独立 `texture` 不需要该文件。其他平台沿用各自的 Skia SDK。

`--locales` 选择界面文案，`--languages` 选择构建时保留的 ICU 词典。两者互相独立。删除中文翻译不会影响中文文档排版。新增泰语翻译时，若还需泰语词典分词，需为应用选择含该词典的 ICU 配置并重建。字体仍由系统或应用提供。

## 构建

默认使用 `zh-en`，面向简体中文、繁体中文和英文。两种中文共享词典，英文断行规则在基础包中。该配置与显式指定 `zh-Hans,zh-Hant,en` 的资源逐字节相同。已有 Skia 构建环境中直接编译即可。自定义语言使用逗号分隔的列表，支持基本语言、脚本和地区，例如 `zh-Hant-TW`。可用 `RUVIS_ICU_PROFILE` 选预设，或只设置 `RUVIS_ICU_LANGUAGES`，后者自动选择 `custom`。两者同时设置时预设只能是 `custom`。同一输出目录一次只构建一种组合。并行或保留不同版本时分别使用不同的 `--target-dir` 和交付目录。

```powershell
cargo build --locked --release -p ruvis --features desktop --example grid
$env:RUVIS_ICU_LANGUAGES = 'en,zh-Hans,zh-Hant,ja,ko,th'
cargo build --locked --release -p ruvis --features desktop --example grid --target-dir target/asia
Remove-Item -LiteralPath Env:RUVIS_ICU_LANGUAGES
```

Windows 原生常规 Cargo 目录会自动准备旁文件。分离构建缓存、复制 EXE、cargo install 及自定义安装器请显式部署。打包工具读 Cargo 本轮的构建消息，核对 Skia 特性，从本次 Ruvis 输出目录取数据。它会拒绝把不同数据包混在同一交付目录。

```powershell
python -B tools/icu_build.py --manifest-path crates/ruvis/Cargo.toml --features desktop --example language_layout --dest target/layout-app
```

对下游应用使用 `--manifest-path path/to/Cargo.toml --bin app --dest path/to/output`。打包工具支持 `--languages en,ja,ko` 或 `--profile cjk`，命令行优先。也可写在应用清单中，使用打包工具时生效。普通 Cargo 命令只读取上述环境变量。

```toml
[package.metadata.ruvis.icu]
delivery = "external"
languages = ["zh-Hans", "zh-Hant", "en"]
```

## 数据选择

| 预设 | 保留的分词词典 | 本版字节数 |
|---|---|---:|
| minimal | 无附加词典 | 998,016 |
| zh-en（默认） | 简中、繁中、英文所需数据 | 3,005,392 |
| cjk | 同一份中日韩共享词典 | 3,005,392 |
| multilingual | 全部五本词典 | 3,532,496 |
| full | Skia 完整原包 | 10,824,576 |
| custom | 按所选语言合并去重 | 随组合变化 |

精简包保留完整的换行、字素、句子、分词规则和区域回退资源，以及规范化、Emoji 和布局数据。删除地区排序、日历、时区、货币、编码转换等非排版用途的数据。需要完整 ICU 服务的宿主可选 `full`。

对用户输入可能包含泰语、老挝语、缅甸语或高棉语的应用，建议选择 `multilingual`，或在自定义列表里加入对应语言。

选择 `zh`、`ja`、`ko` 中任何一种都会带入共享词典。`th`、`lo`、`km` 和 `my` 各带入自己的词典。基本语言需在原包中有对应资源，脚本和地区只校验语法。语言选项不限制输入文字，也不会安装字体。缺少相应词典时，连续无空格段落可能无法在词间换行，导致文字超出可用宽度并被裁剪。应用仍应通过文字样式指定实际内容的语言。见 [ICU 边界分析](https://unicode-org.github.io/icu/userguide/boundaryanalysis/)。

## 数据来源与排错

构建脚本使用本机构建依赖内的 Skia SDK 提取原包，或通过 `RUVIS_ICU_SOURCE` 指定相同文件的绝对路径。固定版本为 skia-bindings 0.157.0、ICU 78 小端 CmnD v1，原包 SHA-256 为 `e1ed8f674bb8449731b79cae956042da59f9ecbd37c8d3f86586a22b4836e5b2`。更新 SDK 时要重审目录、保留项、授权及实际语言测试。裁剪只重建资源目录和偏移量，保留版权头、条目原始字节和对齐。发行时保留依赖的许可证和通知。

应用不能再启用 `skia-safe` 默认特性或 `embed-icudtl`。不要在程序运行时调用 `skia_safe::icu::init()`。包体核对需检查最终 EXE 和整个交付目录。Ruvis 通过 `ui::text_data_profile()` 返回预设，`ui::prepare_text_data()` 可用于启动前的友好提示。场景、画布和文档排版入口自动检查。Windows 按可执行文件所在目录定位，首次检查文件大小和 SHA-256，保留只读句柄。检查结果随进程缓存，修复后重启。缺失、读取失败和不匹配分别返回 `TextDataError::Missing`、`Unreadable`、`Mismatch`。运行时不会联网或恢复完整包。更新时应关闭使用此文件的实例，同时替换程序和数据。

## 验收

运行 `python -B -m unittest discover -s tools -p test_locale_packs.py` 检查打包格式和按语言增删。运行 `cargo test --locked -p ruvis --features desktop --example grid` 检查 Grid 读取逻辑。使用 `grid.exe --lang=zh-CN --snapshot=grid.png` 核对指定语言的离屏画面。

在 Windows 上运行 `cargo test --locked -p ruvis --all-features --test icu`。如要核验原始表和所有字典，请先将 `RUVIS_ICU_SOURCE` 设为完整 SDK 原包的绝对路径，再追加 `-- --include-ignored`。命令需要完整原包，不能指向精简后的文件。运行 `python -B -m unittest discover -s tools -p test_icu_copy.py` 检查打包冲突和损坏数据的处理。

多语言样张可使用 `language_layout.exe --out=images` 导出。它使用系统字体，生成首帧、单行更新、全部更新和排版记录。将本次示例与原本内嵌 ICU 的版本使用相同编译配置构建。每一组目录放入 `grid.exe`、`language_layout.exe` 和对应的外置数据，内嵌版只放两份 EXE。基准程序会检查内嵌版实际包含完整资源。

```text
target/icu-rollout/
  embedded/
  full/
  multilingual/
  zh-en/
```

按需加上 `minimal/`、`cjk/` 和 `custom/`。依次运行各项测量。桌面项会创建真实 Grid 窗口，建议使用独立桌面。画面对照需要 Pillow，时间采样不需要。

```powershell
python -B tools/icu_bench.py target/icu-rollout --mode bench
python -B tools/icu_bench.py target/icu-rollout --mode desktop
python -B tools/icu_bench.py target/icu-rollout --mode compare
```

结果在对照目录的 `report/` 下。桌面启动耗时从创建进程前计算至收到首个呈现回调输出，包含管道开销。离屏首帧从进入 main 计算至 CPU 渲染返回。两者都不会测出显示器实际出光时刻。内存采用独立进程的峰值工作集和峰值私有提交量。体积包含程序与运行所需数据，ZIP 仅用于比较压缩体积。
