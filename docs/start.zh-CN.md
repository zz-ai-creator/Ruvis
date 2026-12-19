# 第一个场景

[文档导航](README.zh-CN.md) · [English](start.md)

在仓库根目录运行[事件跟踪示例](../crates/ruvis/examples/trace.rs)，无需窗口即可验证布局与输入。

```sh
cargo run --locked -p ruvis --features ui --example trace
```

示例会记录一次激活。在仓库同级目录创建 Rust 二进制项目，引用本地源码即可运行下面的最小示例。

```toml
[dependencies]
ruvis = { path = "../Ruvis/crates/ruvis", features = ["ui"] }
```

将以下内容写入 `src/main.rs`，执行 `cargo run`。面板有无障碍名称，未绘制文字。最后一条断言检查中心像素。

```rust
use ruvis::ui::{taffy::prelude::*, Change, Ink, Input, Role, Scene, Visual};

fn main() {
    let mut scene = Scene::new(160, 64, 1.0).unwrap();
    let button = scene.append(
        scene.root(),
        Style {
            size: Size { width: length(120.), height: length(40.) },
            ..Default::default()
        },
        Visual::Panel(Ink::Accent, 6.),
    ).unwrap();
    scene.control(button, "Save", Role::Button).unwrap();
    scene.render().unwrap();

    scene.dispatch(Input::Down(10, 12));
    assert_eq!(scene.dispatch(Input::Up(10, 12)), Some(button));
    scene.apply(vec![Change::Accent(0x6244ce)]).unwrap();
    let frame = scene.render().unwrap();
    assert!(frame.damage.is_some());
    assert_eq!(scene.pixels()[20 * 160 + 60] & 0xffffff, 0x6244ce);
}
```

首次指针事件之前先渲染，命中测试才能使用已计算的边界。激活事件返回句柄，由应用决定如何更新。要打开窗口，请运行[桌面示例](../README.zh-CN.md)。

[场景所有权与帧生命周期](architecture.zh-CN.md) · [指针、键盘与焦点](input.zh-CN.md)
