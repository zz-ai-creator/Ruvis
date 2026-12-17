# Windows accessibility adapter

Derived from [AccessKit 0.35.3](https://github.com/AccessKit/accesskit/tree/6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8/adapters/windows).
The original Rust sources retain the upstream notices. See LICENSE-MIT, LICENSE-APACHE and LICENSE.chromium.

Ruvis changes the package identity and adds one per-context announcement on the first successful root-to-child navigation in context.rs and node.rs. No focus event is synthesized.

## Integration

The package is a local path dependency on Windows. The workspace lockfile pins the application build. The standalone adapter suite uses its own dependency resolution. Ship the included license files with the adapter. The adapted package must be available under its own name before publishing a dependent package to a registry.

The Windows subtree is discoverable on successful navigation from the root to a real child. The adapter announces this transition to WPF via the WinEvent convention used by [WindowShowOrOpenTracker](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/UIAutomation/UIAutomationClient/MS/Internal/Automation/WindowShowOrOpenTracker.cs). [ClientEventManager](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/UIAutomation/UIAutomationClient/MS/Internal/Automation/ClientEventManager.cs) then attaches in-scope listeners. This convention is an implementation detail of WPF. The adapter releases the tree lock before notifying clients. The original UIA focus events still come from AccessKit.

The regression in src/tests/simple.rs uses a process-scoped WinEvent hook and checks two independent window lifetimes with repeated navigation. Run on a Windows desktop:

```sh
cargo test --manifest-path vendor/accesskit_windows/Cargo.toml --target-dir target fragment_announced_once_for_each_window
```

When updating, compare the upstream context, fragment navigation and event dispatch code. Remove the local divergence when the upstream provider supports the same lifecycle and passes both listener registration orders.
