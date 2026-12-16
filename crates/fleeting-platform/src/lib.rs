//! 平台能力抽象。业务层只依赖 [`Platform`] trait；具体实现按操作系统分别编译。
//!
//! - Windows：当前正式支持的桌面端，提供原生 Toast、开机自启与显示器工作区。
//! - macOS：保留同名接口与空实现，后续在 `mac` 模块中替换为真正实现即可，
//!   业务层（fleeting-service）与界面层不需要改动。

use std::path::Path;
use std::sync::Arc;

use fleeting_core::Id;

pub const APP_ID: &str = "Jgao.Fleeting.Liunian";
pub const APP_NAME: &str = "Fleeting 流年";
pub const APP_NAME_SHORT: &str = "流年";

/// 物理像素矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PxRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PxRect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// 通知类型，决定通知上的动作按钮回调。
#[derive(Clone, Debug)]
pub enum NoteKind {
    Brief,
    Reminders(Vec<Id>),
}

/// 用户点击通知正文或按钮后回传的动作。
#[derive(Clone, Debug)]
pub enum NotifyAction {
    /// 打开主窗口并回到「今天」。
    OpenToday,
    SnoozeBrief,
    SnoozeReminders(Vec<Id>),
}

pub type ActionHandler = Arc<dyn Fn(NotifyAction) + Send + Sync>;

/// 操作系统适配接口。
pub trait Platform: Send + Sync {
    /// 首次启动时注册进程身份（Windows 的 AUMID 与通知图标等）。
    fn init(&self, icon_png: &Path);
    fn set_autostart(&self, enabled: bool) -> Result<(), String>;
    fn autostart_enabled(&self) -> bool;
    fn notify(&self, kind: &NoteKind, title: &str, body: &str) -> Result<(), String>;
    /// 所有显示器工作区（物理像素，已排除任务栏）。空表示由窗口层回退。
    fn work_areas(&self) -> Vec<PxRect>;
    fn cursor_pos(&self) -> Option<(i32, i32)>;
}

/// 创建当前操作系统的实现。`on_action` 在通知回调线程上被调用。
pub fn create(on_action: ActionHandler) -> Arc<dyn Platform> {
    #[cfg(windows)]
    {
        Arc::new(win::WindowsPlatform::new(on_action))
    }
    #[cfg(not(windows))]
    {
        let _ = on_action;
        Arc::new(other::FallbackPlatform)
    }
}

#[cfg(not(windows))]
mod other;
#[cfg(windows)]
mod win;

/// 启动期致命错误提示（Windows 上弹系统对话框，其他平台打到 stderr）。
pub fn fatal_dialog(message: &str) {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        unsafe {
            let _ = MessageBoxW(
                None,
                &HSTRING::from(message),
                &HSTRING::from(APP_NAME),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("{message}");
    }
}
