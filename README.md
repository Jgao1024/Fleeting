# Fleeting 流年

一个可自定义流程的桌面待办工具。把任务放进自己定义的流程里，点一下圆圈完成当前步骤，自动进入下一步并按该步骤的时长重新计时。

- 纯 Rust，原生 `eframe/egui` 界面，数据存本机 SQLite。
- 平台：Windows 10 / 11（64 位 x86-64）。macOS 仅用于开发和跑测试。

## 安装

1. 到 [Releases](https://github.com/Jgao1024/Fleeting/releases) 下载 `Fleeting-Setup-<版本>-x64.exe`（x64 即 x86-64）。
2. 双击安装，默认装到当前用户目录，不需要管理员权限。
3. 首次打开先到「流程」页创建流程（每步设置名称和时长），再用右上角「+ 新建」添加任务。
4. 试用演示数据：`fleeting.exe --seed-demo`（仅数据库为空时生效）。

安装包未签名，SmartScreen 提示时点「更多信息 → 仍要运行」。

## 功能

- **自定义流程**：有序步骤（名称 + 30 分钟～7 天），可调整顺序。修改只影响之后新建的任务。
- **一键流转**：点圆圈完成当前步骤并进入下一步，末步归档到「已完成」，可撤销。
- **改期**：延后 1 小时 / 改到明天 10:00 / 按当前步骤重新计时。
- **提醒**：单次（今天 / 明天 / 后天）、每天、每个工作日，时间下拉选择，到点弹 Windows 通知。
- **回顾**：自动记录每次完成的步骤、流程和提醒，按天查看，可选今天、昨天、最近 7 / 30 天。
- **桌面卡片与托盘**：桌面卡片可拖动，托盘图标显示今天未完成数量。
- **配色**：按时段自动切换四套配色，也可在设置里固定。

快捷键：`N` / `Ctrl+N` 新建，`Esc` 逐层关闭弹窗。

数据位置：`%APPDATA%\Fleeting\fleeting.db`，日志在 `%APPDATA%\Fleeting\logs\`。卸载不会删除。

## 从源码构建

需要最新稳定版 Rust。

```bash
cargo run -p fleeting-app               # 开发运行
cargo build --release -p fleeting-app   # 产出 target/release/fleeting(.exe)
cargo test --workspace
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings
```

安装包见 [`installer/`](installer/)。推送 `v*` 标签后，CI 会构建 x86-64 安装包并创建 GitHub Release。

## 代码结构

```
crates/
├── fleeting-core    # 领域逻辑：流程、任务、提醒、流转状态机
├── fleeting-store   # SQLite 迁移与读写
└── fleeting-app     # egui 界面、托盘、Windows 集成
design/              # 设计稿（不参与构建）
installer/           # Inno Setup 安装脚本
```

## 许可

代码 MIT。内嵌字体 [Noto Sans SC](https://fonts.google.com/noto/specimen/Noto+Sans+SC)（SIL OFL 1.1），许可证见 `crates/fleeting-app/assets/fonts/OFL.txt`。
