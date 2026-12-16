//! Windows 实现：AUMID/Toast 通知、开机自启、显示器工作区。

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use tauri_winrt_notification::{Duration as ToastDuration, Scenario, Toast};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE};
use winreg::RegKey;

use crate::{ActionHandler, NoteKind, NotifyAction, Platform, PxRect, APP_ID, APP_NAME};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Fleeting";

pub struct WindowsPlatform {
    on_action: ActionHandler,
}

impl WindowsPlatform {
    pub fn new(on_action: ActionHandler) -> Self {
        Self { on_action }
    }
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(Some(0))
        .collect()
}

unsafe extern "system" fn enum_proc(
    m: HMONITOR,
    _: HDC,
    _: *mut windows::Win32::Foundation::RECT,
    data: windows::Win32::Foundation::LPARAM,
) -> BOOL {
    let out = &mut *(data.0 as *mut Vec<PxRect>);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(m, &mut info).as_bool() {
        let r = info.rcWork;
        out.push(PxRect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        });
    }
    BOOL(1)
}

impl Platform for WindowsPlatform {
    fn init(&self, icon_png: &Path) {
        let id = wide(APP_ID);
        unsafe {
            if let Err(e) = SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr())) {
                tracing::warn!("设置 AUMID 失败：{e}");
            }
        }
        let res = (|| -> std::io::Result<()> {
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            let (key, _) =
                hkcu.create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
            key.set_value("DisplayName", &APP_NAME)?;
            key.set_value("IconBackgroundColor", &"0")?;
            key.set_value("IconUri", &icon_png.to_string_lossy().to_string())?;
            Ok(())
        })();
        if let Err(e) = res {
            tracing::warn!("注册通知 AUMID 失败：{e}");
        }
    }

    fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY, KEY_WRITE | KEY_SET_VALUE | KEY_READ)
            .map_err(|e| format!("无法打开注册表：{e}"))?;
        if enabled {
            // 开机自启要启动的是 UI 进程；后端只是 UI 拉起的子进程。
            // WinUI 前端在启动后端前通过 FLEETING_UI_EXE 传入自身路径。
            let exe = match std::env::var_os("FLEETING_UI_EXE") {
                Some(path) if !path.is_empty() => std::path::PathBuf::from(path),
                _ => std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?,
            };
            let cmd = format!("\"{}\" --autostart", exe.display());
            key.set_value(RUN_VALUE, &cmd)
                .map_err(|e| format!("写入开机自启失败：{e}"))
        } else {
            match key.delete_value(RUN_VALUE) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("取消开机自启失败：{e}")),
            }
        }
    }

    fn autostart_enabled(&self) -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    }

    fn notify(&self, kind: &NoteKind, title: &str, body: &str) -> Result<(), String> {
        let handler = self.on_action.clone();
        let kind_cb = kind.clone();
        Toast::new(APP_ID)
            .title(title)
            .text1(body)
            .duration(ToastDuration::Long)
            .scenario(Scenario::Reminder)
            .add_button("打开今天", "open")
            .add_button("稍后 10 分钟", "snooze")
            .on_activated(move |action| {
                let ev = match action.as_deref() {
                    Some("snooze") => match &kind_cb {
                        NoteKind::Brief => NotifyAction::SnoozeBrief,
                        NoteKind::Reminders(ids) => NotifyAction::SnoozeReminders(ids.clone()),
                    },
                    _ => NotifyAction::OpenToday,
                };
                (handler)(ev);
                Ok(())
            })
            .show()
            .map_err(|e| e.to_string())
    }

    fn work_areas(&self) -> Vec<PxRect> {
        let mut v: Vec<PxRect> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(enum_proc),
                windows::Win32::Foundation::LPARAM(&mut v as *mut _ as isize),
            );
        }
        v
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).ok().map(|_| (p.x, p.y)) }
    }
}
