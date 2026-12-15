//! Windows 真实实现：单实例、开机自启、AUMID/Toast、显示器工作区。

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri_winrt_notification::{Duration as ToastDuration, Scenario, Toast};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, POINT, RECT, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, MessageBoxW, MB_ICONERROR, MB_OK};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE};
use winreg::RegKey;

use super::{NoteKind, PxRect, APP_ID, APP_NAME};
use crate::events::{Bus, UiEvent};

const MUTEX_NAME: &str = "Local\\Fleeting.Liunian.SingleInstance";
const EVENT_NAME: &str = "Local\\Fleeting.Liunian.Activate";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Fleeting";

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(Some(0))
        .collect()
}

/// 设置进程 AUMID，并在 HKCU 注册通知显示名与图标，使未打包 exe 的 Toast 能显示。
pub fn init_process(icon_png: &Path) {
    let id = wide(APP_ID);
    unsafe {
        if let Err(e) = SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr())) {
            tracing::warn!("设置 AUMID 失败：{e}");
        }
    }
    let res = (|| -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
        key.set_value("DisplayName", &APP_NAME)?;
        key.set_value("IconBackgroundColor", &"0")?;
        key.set_value("IconUri", &icon_png.to_string_lossy().to_string())?;
        Ok(())
    })();
    if let Err(e) = res {
        tracing::warn!("注册通知 AUMID 失败：{e}");
    }
}

pub struct InstanceGuard {
    mutex: usize,
    event: usize,
    stop: Arc<AtomicBool>,
}

/// 返回 `None` 表示已有实例在运行，且已通知它显示主窗口。
pub fn acquire_single_instance() -> Option<InstanceGuard> {
    unsafe {
        let name = wide(MUTEX_NAME);
        let mutex = match CreateMutexW(None, true, PCWSTR(name.as_ptr())) {
            Ok(h) => h,
            Err(e) => {
                tracing::error!("创建单实例互斥量失败：{e}，按单实例继续运行");
                return Some(InstanceGuard {
                    mutex: 0,
                    event: 0,
                    stop: Arc::new(AtomicBool::new(false)),
                });
            }
        };
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        let ev_name = wide(EVENT_NAME);
        let event = CreateEventW(None, false, false, PCWSTR(ev_name.as_ptr())).ok();
        if already {
            if let Some(ev) = event {
                let _ = SetEvent(ev);
                let _ = CloseHandle(ev);
            }
            let _ = CloseHandle(mutex);
            return None;
        }
        Some(InstanceGuard {
            mutex: mutex.0 as usize,
            event: event.map(|h| h.0 as usize).unwrap_or(0),
            stop: Arc::new(AtomicBool::new(false)),
        })
    }
}

impl InstanceGuard {
    /// 监听第二个实例发来的激活信号。
    pub fn spawn_listener(&self, bus: Bus) {
        if self.event == 0 {
            return;
        }
        let ev = self.event;
        let stop = self.stop.clone();
        std::thread::Builder::new()
            .name("single-instance".into())
            .spawn(move || {
                let handle = HANDLE(ev as *mut _);
                while !stop.load(Ordering::Relaxed) {
                    let r = unsafe { WaitForSingleObject(handle, 300) };
                    if r == WAIT_OBJECT_0 {
                        bus.send(UiEvent::OpenToday);
                    }
                }
            })
            .ok();
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // 监听线程最多 300ms 后退出；句柄随进程结束释放，这里不抢先关闭以免线程使用悬空句柄。
        let _ = (self.mutex, self.event);
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(RUN_KEY, KEY_WRITE | KEY_SET_VALUE | KEY_READ)
        .map_err(|e| format!("无法打开注册表：{e}"))?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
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

pub fn autostart_enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

unsafe extern "system" fn enum_proc(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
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

/// 所有显示器的工作区（已排除任务栏），物理像素。
pub fn work_areas() -> Vec<PxRect> {
    let mut v: Vec<PxRect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut v as *mut _ as isize),
        );
    }
    v
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok().map(|_| (p.x, p.y)) }
}

/// 弹出原生 Windows Toast。点击正文 → 打开今天；按钮 → 打开今天 / 稍后 10 分钟。
pub fn notify(kind: &NoteKind, title: &str, body: &str, bus: &Bus) -> Result<(), String> {
    let bus = bus.clone();
    let kind_cb = kind.clone();
    Toast::new(APP_ID)
        .title(title)
        .text1(body)
        .duration(ToastDuration::Long)
        .scenario(Scenario::Reminder)
        .add_button("打开今天", "open")
        .add_button("稍后 10 分钟", "snooze")
        .on_activated(move |action| {
            match action.as_deref() {
                Some("snooze") => match &kind_cb {
                    NoteKind::Brief => bus.send(UiEvent::SnoozeBrief),
                    NoteKind::Reminders(ids) => bus.send(UiEvent::SnoozeReminders(ids.clone())),
                },
                _ => bus.send(UiEvent::OpenToday),
            }
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
}

/// 致命错误提示框（程序无控制台，不弹框用户就看不到原因）。
pub fn show_fatal(msg: &str) {
    let text = wide(msg);
    let title = wide(APP_NAME);
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}
