# Fleeting 流年

一个可自定义流程的桌面待办工具。把任务放进自己定义的流程里，点一下圆圈完成当前步骤，自动进入下一步并按该步骤的时长重新计时。

- **界面**：Windows 原生 **WinUI 3**（C# / Windows App SDK，纯 C# 构建界面）。界面层只负责展示与发送命令，不做排序、计时、流转或持久化。
- **后端**：独立进程 **Rust**（`apps/windows/backend`），承载全部业务规则、数据读写、提醒调度与系统通知。前端通过标准输入/输出上的 NDJSON 协议与后端通信。
- **数据**：本机 SQLite，不联网。
- **当前平台**：Windows 10 / 11（64 位 x86-64）。macOS 端暂不实现，但目录与 Rust 平台抽象已预留。

## 使用

1. 到 [Releases](https://github.com/Jgao1024/Fleeting/releases) 下载最新的 `fleeting-windows-x64.zip`。
2. 解压到任意目录，运行 `Fleeting.exe`；不需要管理员权限，也不需要安装。
3. 首次打开先到「流程」页创建流程（每步设置名称和时长），再用右上角「新建」添加任务。
4. 试用演示数据：`Fleeting.exe --seed-demo`（仅数据库为空时生效）。

便携版未签名，SmartScreen 提示时点「更多信息 → 仍要运行」。

## 功能

- **自定义流程**：有序步骤（名称 + 30 分钟～7 天），可调整顺序。修改只影响之后新建的任务。
- **一键流转**：点圆圈完成当前步骤并进入下一步，末步归档到「已完成」，可撤销。
- **改期**：延后 1 小时 / 改到明天 10:00 / 按当前步骤重新计时。
- **提醒**：单次（今天 / 明天 / 后天）、每天、每个工作日，时间下拉选择，到点弹 Windows 通知。
- **回顾**：自动记录每次完成的步骤、流程和提醒，按天查看，可选今天、昨天、最近 7 / 30 天、全部。
- **桌面卡片**：可拖动、可置顶的无边框今日卡片；与主窗口实时同步。
- **托盘**：关闭到托盘（可在设置里改）、托盘菜单可打开主窗口、切换桌面卡片、退出。
- **配色**：按时段自动切换四套配色，也可在设置里固定。
- **单实例**：重复启动会唤醒已有窗口。

快捷键：`Ctrl+N` 新建，`Esc` 逐层关闭弹窗。

数据位置：`%APPDATA%\Fleeting\fleeting.db`，日志在 `%APPDATA%\Fleeting\logs\`。卸载/删除程序不会删除数据。

## 从源码构建（Windows）

需要 Windows 10/11 x64、最新稳定版 Rust、.NET 8 SDK，以及 Visual Studio 2022（“使用 C++ 的桌面开发”与 Windows 10/11 SDK 组件；WinUI 3 构建所需）。

```powershell
# 1. Rust 后端
cargo build --release -p fleeting-backend

# 2. WinUI 前端（自包含便携版）
dotnet publish apps/windows/frontend/Fleeting.csproj -c Release -r win-x64 --self-contained true `
  -p:Platform=x64 -p:WindowsPackageType=None -p:WindowsAppSDKSelfContained=true -o publish-out

# 3. 确认后端与前端在同一目录
copy target\release\fleeting-backend.exe publish-out\
.\publish-out\Fleeting.exe
```

GitHub Actions（`windows-latest`）会自动完成同样的步骤，并把 `publish-out` 压缩成 `fleeting-windows-x64.zip`。推送 `v*` 标签会创建 GitHub Release 并上传压缩包。

Rust 检查：

```bash
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## 代码结构

```
apps/
├── windows/
│   ├── backend/           # Rust 后端进程：NDJSON 协议、调度循环
│   └── frontend/          # WinUI 3 界面（纯 C#）：主窗口、桌面卡片、托盘、设置
├── macos/                 # macOS 端预留目录（暂未实现）
crates/
├── fleeting-core          # 领域模型与状态机（纯 Rust）
├── fleeting-store         # SQLite 迁移与读写
├── fleeting-platform      # 系统能力抽象；Windows 原生实现，其他平台用回退实现
├── fleeting-service       # 应用服务：把领域 / 存储 / 平台能力组织成用例与快照
└── fleeting-brand         # 品牌图标与字体资源
design/                    # 设计稿与原型（不参与构建）
```

界面层不直接读写数据库，也不自己计算下一提醒、超时或排序；它只保存最近一份 Rust 快照，并把点击事件转成命令；窗口位置、DPI 换算和窗口夹取由 WinUI 层完成，后端只持久化保存的坐标。协议格式：

- 请求（UI → 后端）：`{"id":"1","cmd":"advance_task","args":{"id":"..."}}`
- 应答（后端 → UI）：`{"id":"1","ok":true,"data":{...}}` 或 `{"id":"1","ok":false,"error":"..."}`
- 事件（后端 → UI）：`{"event":"snapshot","data":{...}}`、`{"event":"open-today","data":null}`

### 以后加 macOS

1. 在 `apps/macos/` 新建前端（例如 SwiftUI 或复用同一套协议的任意原生界面）。
2. 在 `crates/fleeting-platform/src/` 增加 macOS 对应的 `Platform` 实现，并在 `lib.rs` 的 `create` 中按平台选择。
3. 复用 `fleeting-core` / `fleeting-store` / `fleeting-service`，macOS 前端接同一组快照与命令；也可单独建 `apps/macos/backend` 复用同一批 crate。

## 许可

代码 MIT。品牌图标渲染使用内嵌的 [Noto Sans SC](https://fonts.google.com/noto/specimen/Noto+Sans+SC) 子集（SIL OFL 1.1），许可证见 `crates/fleeting-brand/assets/fonts/OFL.txt`。
