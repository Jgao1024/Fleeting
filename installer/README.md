# 安装包构建

`fleeting.iss` 是 [Inno Setup 6](https://jrsoftware.org/isinfo.php) 脚本，由 CI（`.github/workflows/ci.yml`）在 Windows 上编译。

- `ChineseSimplified.isl`：简体中文向导语言包，来自 [kira-96/Inno-Setup-Chinese-Simplified-Translation](https://github.com/kira-96/Inno-Setup-Chinese-Simplified-Translation)（MIT 许可）。
- 默认安装到当前用户目录（无需管理员权限），创建带 AppUserModelID 的开始菜单快捷方式，使 Windows 通知归属本应用。
- 卸载会清理开机自启项与通知注册表项，保留用户数据（`%APPDATA%\Fleeting`）。
