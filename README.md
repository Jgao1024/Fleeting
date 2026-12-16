# Fleeting 流年

一个可自定义流程的桌面待办工具。把任务放进自己定义的流程里，点一下圆圈完成当前步骤，自动进入下一步并按该步骤的时长重新计时。

- **界面**：Windows 原生 **WinUI 3**（C# / Windows App SDK，纯 C# 构建界面）。界面层只负责展示与发送命令，不做排序、计时、流转或持久化。
- **后端**：独立进程 **Rust**（`apps/windows/backend`），承载全部业务规则、数据读写、提醒调度与系统通知。前端通过标准输入/输出上的 NDJSON 协议与后端通信。
- **启动器**：原生 Rust 进程 **`Fleeting.exe`**（源码在 `apps/windows/launcher`），负责检查并准备共享运行时，然后启动真正的界面进程 `Fleeting.UI.exe` 与后端。
- **数据**：本机 SQLite，不联网。
- **当前平台**：Windows 10 / 11（64 位 x86-64）。macOS 端暂不实现，但目录与 Rust 平台抽象已预留。

## 使用

1. 到 [Releases](https://github.com/Jgao1024/Fleeting/releases) 下载最新的 `Fleeting-Setup-<版本>.exe`（例如 `Fleeting-Setup-0.1.2.exe`）。
2. 双击安装程序，按向导完成安装（默认装到当前用户目录 `%LOCALAPPDATA%\Programs\Fleeting`，可选桌面快捷方式，不需要管理员权限）。完成后从开始菜单或桌面运行 `Fleeting`；首次运行会检查下面两个共享运行时，缺失时提示从微软官方下载并安装。
3. 首次打开先到「流程」页创建流程（每步设置名称和时长），再用右上角「新建」添加任务。
4. 试用演示数据：`Fleeting.exe --seed-demo`（仅数据库为空时生效）。

安装程序未签名，SmartScreen 提示时点「更多信息 → 仍要运行」。

### 共享运行时

Fleeting 面向 Windows 10（1809 及以上）/ 11 x64，依赖以下两个由微软提供、可被多个应用共用的运行时；安装包里不重复携带它们：

- **.NET 10 桌面运行时（x64）**。应用按 `net10.0` 编译并设置 `RollForward=Major`，所以本机若只装了更新的主版本（例如 .NET 11）也会直接使用。
- **Windows App Runtime 2.7.2（x64）**，对应 Windows App SDK 2.7.2；引导器通过官方 bootstrap 接受 2.7.2 或更新的兼容 2.x 版本。

`Fleeting.exe` 启动时先检测：都满足时直接启动 `Fleeting.UI.exe`。有缺失时会列出缺的组件并询问是否立即从微软官方下载安装。选「是」后，Windows 会弹出权限确认（UAC），请选择「是」；安装约需几分钟并需要联网，完成后自动继续启动 Fleeting。选「否」则退出，下次运行会再次检查。

- 官方页面：[.NET 10 下载](https://dotnet.microsoft.com/download/dotnet/10.0)
- 官方安装包：[Windows App Runtime 2.7.2 x64](https://aka.ms/windowsappsdk/2.7/2.7.2/windowsappruntimeinstall-x64.exe)

只有安装缺失运行时的那一刻需要管理员确认，由 Windows UAC 完成。界面本体是 `Fleeting.UI.exe`，请始终从开始菜单、桌面或安装目录里的 `Fleeting.exe` 启动，并保持安装目录完整。启动与排错日志在本机 `%TEMP%\fleeting-launcher.log`。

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

需要 Windows 10/11 x64、最新稳定版 Rust、.NET 10 SDK，以及 Visual Studio 2022（“使用 C++ 的桌面开发”与 Windows 10/11 SDK 组件；WinUI 3 构建所需）。本机还需要安装上面两个共享运行时才能直接运行。

```powershell
# 1. Rust 后端与启动器
cargo build --release -p fleeting-backend -p fleeting-launcher

# 2. WinUI 前端（共享运行时）
dotnet publish apps/windows/frontend/Fleeting.csproj -c Release -r win-x64 --self-contained false `
  -p:Platform=x64 -p:WindowsPackageType=None -p:WindowsAppSDKSelfContained=false -o publish-out

# 3. 可选：制作单文件安装程序（需要 Inno Setup 6，ISCC 在 PATH 中）
iscc "/DMyAppVersion=0.1.2" apps\windows\installer\Fleeting.iss

# 或者直接运行发布目录里的启动器
.\publish-out\Fleeting.exe
```

GitHub Actions（`windows-latest`）会自动完成构建，并用 Inno Setup 把 `publish-out` 打成一个单文件安装程序 `release-artifacts\Fleeting-Setup-<版本>.exe`。推送到 `main`、提交 PR 或手动触发时，还会在 Windows 上静默安装这个安装程序、安装两个官方运行时、用 `Fleeting.exe` 实际启动并确认 `Fleeting.UI.exe` 与后端进程存活、截图桌面。推送 `v*` 标签会创建 GitHub Release，并只上传这个 EXE 安装程序（不再上传压缩包）。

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
│   ├── frontend/          # WinUI 3 界面（纯 C#）：主窗口、桌面卡片、托盘、设置
│   ├── launcher/          # Rust 启动器：检测/安装共享运行时，启动 Fleeting.UI.exe
│   └── installer/         # Inno Setup 脚本：把发布目录打成单文件安装程序 EXE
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
