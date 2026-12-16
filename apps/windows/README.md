# Fleeting for Windows

WinUI 3（C#，纯代码构建界面）+ Rust 后端进程。

```
apps/windows/
├── backend/      # Rust 后端进程：协议适配、调度循环、通知与数据读写
├── frontend/     # WinUI 3 界面：主窗口、桌面卡片、托盘、设置
├── launcher/     # Rust 启动器：检查共享运行时，缺失时调用微软官方安装包，然后启动界面
├── installer/    # Inno Setup 脚本：把 publish-out 打成单文件安装程序 EXE
└── README.md
```

## 分工

- 所有业务规则在 `crates/`（core / store / platform / service）；`backend` 只做协议适配与每秒调度循环。
- 界面层（`frontend/`）只缓存后端快照并转发命令，不写数据库、不计算排序/超时/下一次提醒。
- 发布产物里 `Fleeting.exe` 是启动器，`Fleeting.UI.exe` 才是 WinUI 界面；请从 `Fleeting.exe` 启动。
- 系统托盘用 Win32 `Shell_NotifyIcon` 在界面层实现；通知、开机自启、窗口位置持久化等系统能力由 Rust 后端提供。
- 通信：后端子进程的标准输入/输出，UTF-8 NDJSON；格式见根目录 README。

## 共享运行时

界面以 `net10.0-windows10.0.19041.0` 为目标（`RollForward=Major`，允许更新的主版本），引用 Windows App SDK 2.7.2；两者都是共享运行时（`SelfContained=false`、`WindowsAppSDKSelfContained=false`）。需要：

- .NET 10 桌面运行时 x64（或更新的主版本）
- Windows App Runtime 2.7.2 x64（或更新的兼容 2.x）

`launcher/` 是无第三方依赖的 Windows 原生 Rust 程序，仅用 Win32 API 检测和启动：扫描 `Microsoft.WindowsDesktop.App` 版本并使用 `Microsoft.WindowsAppRuntime.Bootstrap.dll` 的 `MddBootstrapInitialize2` 检查 Windows App Runtime。缺哪个就下载哪个官方安装包（临时目录 `%TEMP%\FleetingRuntimeInstall`，安装需 UAC），装完重新检测再启动界面；参数会原样传给 `Fleeting.UI.exe`。日志在 `%TEMP%\fleeting-launcher.log`。

## 开发

本机需先安装 .NET 10 SDK 以及上面的共享运行时。

```powershell
# 先构建后端，再让前端启动它（不要同时开两个后端）
cargo build -p fleeting-backend
$env:FLEETING_BACKEND_EXE = (Resolve-Path target\debug\fleeting-backend.exe).Path
dotnet run --project apps/windows/frontend/Fleeting.csproj -c Debug -p:Platform=x64
```

界面默认在 exe 同目录找 `fleeting-backend.exe`；上面的 `FLEETING_BACKEND_EXE` 只用于开发。需要演示数据时加上启动参数：`dotnet run --project apps/windows/frontend/Fleeting.csproj -c Debug -p:Platform=x64 -- --seed-demo`（仅数据库为空时生效）。

## 打包

```powershell
cargo build --release -p fleeting-backend -p fleeting-launcher
dotnet publish apps/windows/frontend/Fleeting.csproj -c Release -r win-x64 --self-contained false `
  -p:Platform=x64 -p:WindowsPackageType=None -p:WindowsAppSDKSelfContained=false -o publish-out
```

csproj 的发布目标会把 `fleeting-backend.exe` 与启动器 `fleeting-launcher.exe`（改名为 `publish-out\Fleeting.exe`）复制到发布目录。产出中 `Fleeting.UI.exe` 是界面本体，`Fleeting.UI.pri` 是它启动所需的资源索引。

单文件安装程序（需要 Inno Setup 6）：

```powershell
iscc "/DMyAppVersion=0.1.2" apps\windows\installer\Fleeting.iss
# 产出 release-artifacts\Fleeting-Setup-0.1.2.exe
```

安装程序默认装到 `%LOCALAPPDATA%\Programs\Fleeting`，不需要管理员权限；GitHub Actions 只上传这个 EXE 到 Release，并在 Windows 上静默安装它、安装官方共享运行时后实际启动验证。
