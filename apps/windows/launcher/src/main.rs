#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    {
        std::process::exit(windows_impl::run());
    }
    #[cfg(not(windows))]
    {
        eprintln!("fleeting-launcher is the Windows entry point for Fleeting.");
    }
}

#[cfg(windows)]
mod windows_impl {
    use std::env;
    use std::ffi::{c_void, OsString};
    use std::fmt::Write as _;
    use std::fs::{self, OpenOptions};
    use std::io::Write as _;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    const APP_NAME: &str = "Fleeting 流年";
    const UI_EXE: &str = "Fleeting.UI.exe";
    const BACKEND_EXE: &str = "fleeting-backend.exe";
    const BOOTSTRAP_DLL: &str = "Microsoft.WindowsAppRuntime.Bootstrap.dll";
    const MIN_DOTNET_MAJOR: u16 = 10;

    // Windows App SDK 2.7.2: major/minor 2.7, versionTag "", minimum 2.7.2.0.
    const WINDOWS_APP_SDK_MAJOR_MINOR: u32 = 0x0002_0007;
    const WINDOWS_APP_SDK_MIN_VERSION: u64 = 0x0002_0007_0002_0000;

    const DOTNET_RUNTIME_URL: &str =
        "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/10.0.16/windowsdesktop-runtime-10.0.16-win-x64.exe";
    const DOTNET_RUNTIME_FILE: &str = "windowsdesktop-runtime-10.0.16-win-x64.exe";
    const DOTNET_HELP_URL: &str = "https://dotnet.microsoft.com/download/dotnet/10.0";
    const APP_RUNTIME_URL: &str =
        "https://aka.ms/windowsappsdk/2.7/2.7.2/windowsappruntimeinstall-x64.exe";
    const APP_RUNTIME_FILE: &str = "WindowsAppRuntimeInstall-2.7.2-x64.exe";

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const MB_OK: u32 = 0;
    const MB_YESNO: u32 = 4;
    const IDYES: i32 = 6;
    const MB_ICONERROR: u32 = 0x10;
    const MB_ICONWARNING: u32 = 0x30;
    const MB_ICONINFORMATION: u32 = 0x40;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, style: u32)
            -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PackageVersion {
        version: u64,
    }

    type BootstrapInitialize2 =
        unsafe extern "system" fn(u32, *const u16, PackageVersion, u32) -> i32;
    type BootstrapShutdown = unsafe extern "system" fn();

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct DotnetVersion {
        major: u16,
        minor: u16,
        patch: u16,
    }

    enum AppRuntimeStatus {
        Ready,
        Missing,
        Broken(String),
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn wide_path(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn message_box(text: &str, style: u32) -> i32 {
        let text = wide(text);
        let caption = wide(APP_NAME);
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), style) }
    }

    fn show_error(text: &str) {
        log_line(&format!("ERROR: {text}"));
        message_box(text, MB_OK | MB_ICONERROR);
    }

    fn show_info(text: &str) {
        message_box(text, MB_OK | MB_ICONINFORMATION);
    }

    fn confirm(text: &str) -> bool {
        message_box(text, MB_YESNO | MB_ICONWARNING) == IDYES
    }

    fn log_line(text: &str) {
        let path = env::temp_dir().join("fleeting-launcher.log");
        let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
            return;
        };
        let _ = writeln!(file, "[launcher] {text}");
    }

    fn parse_version(name: &str) -> Option<DotnetVersion> {
        let mut parts = name.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = match parts.next() {
            Some(patch) => patch.parse().ok()?,
            None => 0,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(DotnetVersion {
            major,
            minor,
            patch,
        })
    }

    fn find_dotnet_in(root: &Path) -> Option<DotnetVersion> {
        let base = root.join("shared").join("Microsoft.WindowsDesktop.App");
        let entries = fs::read_dir(base).ok()?;
        entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| parse_version(&entry.file_name().to_string_lossy()))
            .filter(|version| version.major >= MIN_DOTNET_MAJOR)
            .max()
    }

    fn installed_dotnet() -> Option<DotnetVersion> {
        let mut roots = Vec::new();
        if let Some(root) = env::var_os("DOTNET_ROOT") {
            roots.push(PathBuf::from(root));
        }
        let program_dir = env::var_os("ProgramFiles").map_or_else(
            || PathBuf::from(r"C:\Program Files\dotnet"),
            |root| PathBuf::from(root).join("dotnet"),
        );
        roots.push(program_dir);
        roots
            .into_iter()
            .filter_map(|root| find_dotnet_in(&root))
            .max()
    }

    fn has_pri_file(dir: &Path) -> bool {
        fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pri"))
            })
        })
    }

    fn windows_app_runtime_status(dir: &Path) -> AppRuntimeStatus {
        let dll = dir.join(BOOTSTRAP_DLL);
        if !dll.is_file() {
            return AppRuntimeStatus::Broken(format!(
                "安装包不完整：缺少 {BOOTSTRAP_DLL}。\n请重新解压完整的 fleeting-windows-x64.zip 后再运行。"
            ));
        }

        let dll_wide = wide_path(&dll);
        let module = unsafe { LoadLibraryW(dll_wide.as_ptr()) };
        if module.is_null() {
            let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            return AppRuntimeStatus::Broken(format!(
                "无法加载 {BOOTSTRAP_DLL}（错误 {code}）。\n请把整个压缩包解压到普通目录后再运行，不要只复制单个 exe。"
            ));
        }

        let init = unsafe { GetProcAddress(module, c"MddBootstrapInitialize2".as_ptr().cast()) };
        let shutdown = unsafe { GetProcAddress(module, c"MddBootstrapShutdown".as_ptr().cast()) };
        if init.is_null() || shutdown.is_null() {
            return AppRuntimeStatus::Broken(format!(
                "{BOOTSTRAP_DLL} 版本不匹配，请重新解压完整的 fleeting-windows-x64.zip。"
            ));
        }

        let init: BootstrapInitialize2 = unsafe { std::mem::transmute(init) };
        let shutdown: BootstrapShutdown = unsafe { std::mem::transmute(shutdown) };
        let tag = wide("");
        let hr = unsafe {
            init(
                WINDOWS_APP_SDK_MAJOR_MINOR,
                tag.as_ptr(),
                PackageVersion {
                    version: WINDOWS_APP_SDK_MIN_VERSION,
                },
                0,
            )
        };
        if hr >= 0 {
            unsafe { shutdown() };
            AppRuntimeStatus::Ready
        } else {
            log_line(&format!(
                "Windows App Runtime not found (HRESULT 0x{:08X})",
                hr as u32
            ));
            AppRuntimeStatus::Missing
        }
    }

    fn powershell_path() -> PathBuf {
        if let Some(root) = env::var_os("SystemRoot") {
            let path = PathBuf::from(root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            if path.is_file() {
                return path;
            }
        }
        PathBuf::from("powershell.exe")
    }

    fn ps_quote(value: &str) -> String {
        format!("'{}'", value.replace('\'', "''"))
    }

    fn run_powershell(script: &str) -> Result<i32, String> {
        let output = Command::new(powershell_path())
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|error| format!("无法启动 Windows PowerShell：{error}"))?;
        Ok(output.status.code().unwrap_or(-1))
    }

    fn download_file(url: &str, destination: &Path) -> Result<(), String> {
        let _ = fs::remove_file(destination);
        let script = format!(
            "$ErrorActionPreference='Stop'; [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
             Invoke-WebRequest -UseBasicParsing -Uri {} -OutFile {} -TimeoutSec 600",
            ps_quote(url),
            ps_quote(&destination.to_string_lossy())
        );
        let code = run_powershell(&script)?;
        if code == 0 && destination.is_file() {
            Ok(())
        } else {
            Err(format!("下载失败（PowerShell 退出码 {code}）"))
        }
    }

    fn run_installer_elevated(path: &Path, args: &[&str]) -> Result<i32, String> {
        let arguments = args
            .iter()
            .map(|arg| ps_quote(arg))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!(
            "$ErrorActionPreference='Stop'; try {{ \
               $process = Start-Process -FilePath {} -ArgumentList @({}) -Verb RunAs -Wait -PassThru -ErrorAction Stop; \
               exit $process.ExitCode \
             }} catch {{ exit 1 }}",
            ps_quote(&path.to_string_lossy()),
            arguments
        );
        run_powershell(&script)
    }

    fn install_dir() -> PathBuf {
        let dir = env::temp_dir().join("FleetingRuntimeInstall");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn install_dotnet(dir: &Path) -> Result<(), String> {
        let installer = dir.join(DOTNET_RUNTIME_FILE);
        log_line("Downloading .NET 10 Desktop Runtime");
        download_file(DOTNET_RUNTIME_URL, &installer).map_err(|reason| {
            format!(
                "下载 .NET 10 桌面运行时失败：{reason}\n\n请从微软官方页面手动下载并安装：\n{DOTNET_HELP_URL}\n\n安装完成后重新运行 Fleeting。"
            )
        })?;
        log_line("Running .NET 10 Desktop Runtime installer");
        let result = run_installer_elevated(&installer, &["/install", "/passive", "/norestart"]);
        let _ = fs::remove_file(&installer);
        match result {
            Ok(0 | 3010 | 1641) => Ok(()),
            Ok(code) => Err(format!(
                "安装 .NET 10 桌面运行时失败（退出码 {code}）。\n可能是取消了 Windows 权限确认。\n\n请从微软官方页面手动安装：\n{DOTNET_HELP_URL}\n\n安装完成后重新运行 Fleeting。"
            )),
            Err(reason) => Err(format!(
                "启动 .NET 10 桌面运行时安装器失败：{reason}\n\n请从微软官方页面手动安装：\n{DOTNET_HELP_URL}"
            )),
        }
    }

    fn install_windows_app_runtime(dir: &Path) -> Result<(), String> {
        let installer = dir.join(APP_RUNTIME_FILE);
        log_line("Downloading Windows App Runtime 2.7.2");
        download_file(APP_RUNTIME_URL, &installer).map_err(|reason| {
            format!(
                "下载 Windows App Runtime 2.7.2 失败：{reason}\n\n请从微软官方链接手动下载并安装：\n{APP_RUNTIME_URL}\n\n安装完成后重新运行 Fleeting。"
            )
        })?;
        log_line("Running Windows App Runtime installer");
        let result = run_installer_elevated(&installer, &["--quiet"]);
        let _ = fs::remove_file(&installer);
        match result {
            Ok(0) => Ok(()),
            Ok(code) => Err(format!(
                "安装 Windows App Runtime 2.7.2 失败（退出码 {code}）。\n可能是取消了 Windows 权限确认。\n\n请从微软官方链接手动安装：\n{APP_RUNTIME_URL}\n\n安装完成后重新运行 Fleeting。"
            )),
            Err(reason) => Err(format!(
                "启动 Windows App Runtime 安装器失败：{reason}\n\n请从微软官方链接手动安装：\n{APP_RUNTIME_URL}"
            )),
        }
    }

    fn launch_ui(dir: &Path, args: &[OsString]) -> i32 {
        log_line("Starting Fleeting.UI.exe");
        let mut command = Command::new(dir.join(UI_EXE));
        command
            .current_dir(dir)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match command.spawn() {
            Ok(_) => 0,
            Err(error) => {
                show_error(&format!(
                    "无法启动 {UI_EXE}：{error}\n\n请重新解压完整的 fleeting-windows-x64.zip 后再运行。"
                ));
                1
            }
        }
    }

    pub fn run() -> i32 {
        log_line("Launcher started");
        let exe_dir = match env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
        {
            Some(dir) => dir,
            None => {
                show_error("无法确定 Fleeting 所在目录，请重新解压完整的压缩包后再运行。");
                return 1;
            }
        };

        if !exe_dir.join(UI_EXE).is_file() || !exe_dir.join(BACKEND_EXE).is_file() {
            show_error(&format!(
                "安装包不完整：缺少 {UI_EXE} 或 {BACKEND_EXE}。\n\n请重新解压完整的 fleeting-windows-x64.zip，不要只复制单个文件。"
            ));
            return 1;
        }
        if !has_pri_file(&exe_dir) {
            show_error("安装包不完整：缺少应用资源文件（.pri）。\n\n请重新解压完整的 fleeting-windows-x64.zip 后再运行。");
            return 1;
        }

        let mut dotnet_missing = installed_dotnet().is_none();
        let mut app_runtime_missing = match windows_app_runtime_status(&exe_dir) {
            AppRuntimeStatus::Ready => false,
            AppRuntimeStatus::Missing => true,
            AppRuntimeStatus::Broken(message) => {
                show_error(&message);
                return 1;
            }
        };
        let args = env::args_os().skip(1).collect::<Vec<_>>();
        if !dotnet_missing && !app_runtime_missing {
            return launch_ui(&exe_dir, &args);
        }

        let mut missing = String::new();
        if dotnet_missing {
            missing.push_str("• .NET 10 桌面运行时（x64，兼容已安装的更新主版本）\n");
        }
        if app_runtime_missing {
            missing.push_str("• Windows App Runtime 2.7.2（x64，兼容已安装的更新 2.x 版本）\n");
        }
        log_line(&format!("Missing runtimes:\n{missing}"));
        let prompt = format!(
            "Fleeting 需要以下共享运行时，但当前电脑没有安装兼容版本：\n\n{missing}\n\
             是否现在从微软官方下载并安装缺失的组件？\n（需要联网；安装时 Windows 会弹出权限确认 UAC，请选择“是”）"
        );
        if !confirm(&prompt) {
            return 0;
        }
        show_info(
            "即将从微软官方下载并安装缺失的运行时。\n\n\
             下载可能需要几分钟，期间没有进度窗口；随后会弹出 Windows 权限确认（UAC），请选择“是”。\n\n\
             安装完成前请不要关闭 Fleeting。",
        );

        let temp = install_dir();
        if dotnet_missing {
            if let Err(message) = install_dotnet(&temp) {
                show_error(&message);
                return 1;
            }
            dotnet_missing = installed_dotnet().is_none();
        }
        if app_runtime_missing {
            if let Err(message) = install_windows_app_runtime(&temp) {
                show_error(&message);
                return 1;
            }
            app_runtime_missing = !matches!(
                windows_app_runtime_status(&exe_dir),
                AppRuntimeStatus::Ready
            );
        }

        if dotnet_missing || app_runtime_missing {
            let mut details = String::new();
            if dotnet_missing {
                let _ = writeln!(details, "• .NET 10 桌面运行时（x64）");
            }
            if app_runtime_missing {
                let _ = writeln!(details, "• Windows App Runtime 2.7.2（x64）");
            }
            show_error(&format!(
                "安装后仍未检测到以下运行时：\n\n{details}\n\
                 可能取消了 Windows 权限确认，或者安装需要重启电脑。\n\
                 请重启后重新运行 Fleeting；也可以从微软官方手动安装：\n\
                 .NET：{DOTNET_HELP_URL}\nWindows App Runtime：{APP_RUNTIME_URL}"
            ));
            return 1;
        }

        log_line("Runtimes ready");
        launch_ui(&exe_dir, &args)
    }
}
