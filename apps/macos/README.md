# Fleeting for macOS（预留）

macOS 端暂不实现，这里只固定以后接入时的位置与边界，避免和 Windows 端互相牵连。

计划结构：

```
apps/macos/
├── backend/         # 复用 crates/ 的 Rust 后端；按 macOS 需要另加协议/调度入口
└── frontend/        # 前端（SwiftUI 等原生界面，或复用同一套 NDJSON 协议）
```

接入时需要补齐：

1. `crates/fleeting-platform/src/` 增加 macOS 的 `Platform` 实现（系统通知、登录项/开机自启、屏幕与工作区、托盘等），并在 `lib.rs::create` 中按平台选择实现。
2. `apps/macos/backend`：复用 `fleeting-core / fleeting-store / fleeting-service`，把 Windows 后端 `main.rs` 里的 NDJSON 命令与调度循环抽成跨平台模块（架构上已分层，当前代码只落在 `apps/windows/backend`，未来可整体复用）。
3. macOS 前端：主窗口、菜单栏图标、桌面卡片（无边框透明窗口）、窗口位置恢复；所有业务动作仍只发命令读快照。
4. 打包与 CI：增加 macOS runner，产出 `.app` / `.dmg`。

在完成以上内容前，macOS 只用于开发时跑 Rust 测试与类型检查，`fleeting-platform` 会使用回退实现（无系统通知 / 开机自启）。
