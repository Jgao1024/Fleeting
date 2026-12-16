# Fleeting for Windows

WinUI 3（C#，纯代码构建界面）+ Rust 后端进程。

```
apps/windows/
├── backend/      # Rust 后端进程：协议适配、调度循环、通知与数据读写
├── frontend/     # WinUI 3 界面：主窗口、桌面卡片、托盘、设置
└── README.md
```

## 分工

- 所有业务规则在 `crates/`（core / store / platform / service）；`backend` 只做协议适配与每秒调度循环。
- 界面层（`frontend/`）只缓存后端快照并转发命令，不写数据库、不计算排序/超时/下一次提醒。
- 系统托盘用 Win32 `Shell_NotifyIcon` 在界面层实现；通知、开机自启、窗口位置持久化等系统能力由 Rust 后端提供。
- 通信：后端子进程的标准输入/输出，UTF-8 NDJSON；格式见根目录 README。

## 开发

```powershell
# 先构建后端，再让前端启动它（不要同时开两个后端）
cargo build -p fleeting-backend
$env:FLEETING_BACKEND_EXE = (Resolve-Path target\debug\fleeting-backend.exe).Path
dotnet run --project apps/windows/frontend/Fleeting.csproj -c Debug -p:Platform=x64
```

界面默认在 exe 同目录找 `fleeting-backend.exe`；上面的 `FLEETING_BACKEND_EXE` 只用于开发。需要演示数据时加上启动参数：`dotnet run --project apps/windows/frontend/Fleeting.csproj -c Debug -p:Platform=x64 -- --seed-demo`（仅数据库为空时生效）。

## 打包

```powershell
cargo build --release -p fleeting-backend
dotnet publish apps/windows/frontend/Fleeting.csproj -c Release -r win-x64 --self-contained true `
  -p:Platform=x64 -p:WindowsPackageType=None -p:WindowsAppSDKSelfContained=true -o publish-out
copy target\release\fleeting-backend.exe publish-out\
```

产出为 `publish-out\Fleeting.exe` 及同目录依赖文件。GitHub Actions 会把整个目录压缩为 `fleeting-windows-x64.zip`。
