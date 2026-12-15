# Fleeting 流年

> **给销售用的「一键流转」流程待办桌面客户端。**
> 点一下，就知道下一步做什么、给多久。

Fleeting 流年把销售日常里反复出现的跟进流程——续约、开发新客户、回款、报价审批——做成可以自己定义的**有序流程**。你不需要维护一堆看板、连线和标签，只需要把一个任务放进流程里，剩下的交给大圆圈：**点一下完成当前节点，它自动进入下一步，并按下一步的时长重新计时。**

名字里，`Fleeting` 是转瞬即逝的时刻，`流年` 是客户关系与时间一起流过的样子。

- **技术栈**：纯 Rust。界面是原生 `eframe/egui`（多 viewport），没有 Tauri / Electron / WebView；数据用本机 SQLite（`rusqlite` bundled）。
- **平台**：Windows 10 / 11（x64 为主，另提供 32 位 x86 安装包兜底）。macOS 上可编译、可跑测试，仅用于开发。

## 安装与使用

1. 到 [Releases](https://github.com/Jgao1024/Fleeting/releases) 下载 `Fleeting-Setup-<版本>-x64.exe`（几乎所有 Windows 10/11 电脑选这个；只有 32 位 Windows 才需要 `-x86.exe`）。
2. 双击安装。默认装到当前用户目录，不需要管理员权限。向导里可勾选「桌面快捷方式」「开机自动启动」。
3. 首次打开是空的：先到「流程」页创建一个流程（至少 1 步，每步给时长），再用右上角「+ 新建」添加流程任务或提醒。
4. 想直接试用演示数据：命令行运行 `fleeting.exe --seed-demo`（仅在数据库为空时灌入设计稿里的示例流程/任务/提醒）。

> 安装包未做代码签名，Windows SmartScreen 可能提示「未知发布者」，点「更多信息 → 仍要运行」即可。

## 功能

- **流程**：有序步骤（名称 + 30 分钟～7 天），上移/下移即改「下一步」；只影响之后新建的任务，进行中任务保存创建时的步骤快照；保存/删除后 5.5 秒可撤销。
- **一键流转**：点圆圈完成当前步骤，自动进入下一步并重新计时；末步归档到「全部 → 已完成」，可「恢复」；6 秒内可撤销。
- **改期**：点时间胶囊 → 延后 1 小时 / 改到明天 10:00 / 按当前步骤重新计时（只改这一个任务）。
- **提醒**：单次 / 每天 / 每个工作日（周一至周五，不含法定节假日），到点弹 Windows 通知；点圆圈完成本次，重复提醒在下一次重新出现；关机/睡眠错过的提醒在下次启动时合并补发一次。
- **晨间简报**：每个自然日第一次启动生成一次（含 `--autostart`）：顶部简报条 + 系统通知。
- **桌面卡片**：透明无边框、不占任务栏，默认钉在桌面左侧，可拖动并记住位置；P1 放大；点圆圈直接流转；双击空白处打开主窗口。
- **托盘卡片**：左键单击托盘图标弹出/收起；右键菜单（打开主窗口 / 显示隐藏桌面卡片 / 退出）；图标角标显示今天未完成的任务数。
- **四套配色**：清晨（05–09）/ 白天（09–17）/ 黄昏（17–20）/ 夜晚（20–05）按本地时间自动切换，设置里也可固定。
- **全局 toast**：桌面底部居中，6 秒环形倒计时，可点「撤销」；主窗口收起时同样可见。

### 快捷键

| 键 | 作用 |
| --- | --- |
| `N` / `Ctrl+N` | 新建 |
| `Esc` | 分层关闭：改期菜单 → 弹窗 → 设置抽屉；托盘卡片获得焦点时收起它 |
| 双击标题栏 | 最大化 / 还原 |

### 数据位置

- 数据库：`%APPDATA%\Fleeting\fleeting.db`（SQLite，WAL）
- 日志：`%APPDATA%\Fleeting\logs\`（按天滚动，保留 14 天）
- 卸载不会删除上述用户数据。

## 从源码构建

需要最新稳定版 Rust。

```bash
cargo run -p fleeting-app                 # 开发运行（macOS/Windows）
cargo build --release -p fleeting-app     # 产出 target/release/fleeting(.exe)
cargo test --workspace                    # 领域/存储/布局单元测试
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings
```

- 安装包：见 [`installer/`](installer/)，CI 在 `windows-latest` 上用 Inno Setup 构建；推送 `v*` 标签会自动创建 GitHub Release 并附上 x64 / x86 安装包与裸 exe。
- 无显示器环境验证界面：`cargo run -p fleeting-app --example snapshot -- /tmp/snap`（软件光栅化 egui 输出 PNG）。
- 重新生成图标：`cargo run -p fleeting-app --example gen_icon`。

## 代码结构

```
crates/
├── fleeting-core    # 纯领域逻辑：流程/任务/提醒、流转状态机、简报、格式化、时段配色模式（无 GUI/OS 依赖）
├── fleeting-store   # SQLite 迁移、读取、按差异事务写入、设置存储
└── fleeting-app     # eframe/egui 原生 GUI + 托盘 + Windows 集成
    └── src/platform # Windows：单实例、开机自启、AUMID + Toast、显示器工作区
design/              # 设计稿与可点击原型（只作参照，不参与构建）
installer/           # Inno Setup 安装脚本
```

架构要点：根 viewport 是一个 1×1 的透明宿主窗口，主窗口 / 桌面卡片 / 托盘卡片 / toast 都是它的子 viewport。
「关闭主窗口到托盘」只是不再显示主窗口，所以卡片、调度、托盘不受影响。所有窗口渲染同一份 `AppState`，任何入口操作后立即事务写库。

## 验证状态与已知限制

**已自动验证**（macOS 开发机 + CI `windows-latest`）：`fmt`、`clippy -D warnings`、全部单元测试（核心状态机、提醒调度/补发/去重、SQLite 迁移与差异写入、窗口布局几何）；Windows 目标交叉编译通过；界面经离线渲染逐页检查（中文无方框、四套配色、弹窗、抽屉、卡片、toast）。

**未在真实 Windows 桌面手工验证**（代码已按平台 API 实现，请首次使用时留意）：
- 托盘左键单击弹出、托盘角标显示、右键菜单；
- 原生 Toast 的显示与「打开今天 / 稍后 10 分钟」按钮回调（依赖 AUMID 注册与开始菜单快捷方式，安装程序已创建；若通知不显示，请在设置里点「发送测试通知」并查看日志）；
- 透明无边框卡片的投影/鼠标穿透细节、不占 Alt-Tab、拖动与位置记忆；
- 开机自启（写入 `HKCU\...\Run`，参数 `--autostart`）与单实例激活；
- 多显示器 / 混合 DPI：窗口位置按主窗口所在 DPI 换算，混合缩放比例的多屏可能有偏差。

**设计取舍 / 限制**：
- 关闭主窗口到托盘后任务栏按钮消失（标准托盘应用行为）。恢复方式：托盘右键「打开主窗口」、双击卡片空白处、或再次双击桌面/开始菜单图标（单实例会激活已运行的程序）。
- 工作日提醒不考虑中国法定节假日。
- 提醒通知的「稍后 10 分钟」依赖 Windows 通知按钮回调；若系统关闭了通知或专注助手拦截，只会写日志，不会弹出。
- 已完成任务没有自动清理策略。
- 暂不支持自然语言日期、云同步、多语言。
- 安装包与 exe 均未代码签名。

## 设计稿

所有 UI 设计、可点击原型和交互标注都放在 [`design/`](design/)：

| 内容 | 位置 |
| --- | --- |
| 可点击交互原型（单文件 HTML） | [`design/html/liuzhuan-prototype.html`](design/html/liuzhuan-prototype.html) |
| 设计交付说明（交互、按钮逻辑、动效、演示数据） | [`design/README.md`](design/README.md) |
| 交互标注图 | [`design/exports/`](design/exports/) |

> 设计稿在定名之前完成，界面里沿用了临时名「流转」；正式产品名统一为 **Fleeting 流年**。

## 字体与许可

- 界面字体：内嵌 [Noto Sans SC](https://fonts.google.com/noto/specimen/Noto+Sans+SC)（SIL OFL 1.1），裁剪为 GB2312 汉字 + ASCII + 常用符号，许可证见 `crates/fleeting-app/assets/fonts/OFL.txt`。
- 代码：MIT。
