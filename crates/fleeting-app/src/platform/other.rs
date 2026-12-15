//! 非 Windows 平台（macOS/Linux 开发环境）的降级实现。

use std::path::Path;

use super::{NoteKind, PxRect};
use crate::events::Bus;

pub struct InstanceGuard;

pub fn init_process(_icon_png: &Path) {}

/// 开发环境不做单实例限制。
pub fn acquire_single_instance() -> Option<InstanceGuard> {
    Some(InstanceGuard)
}

impl InstanceGuard {
    pub fn spawn_listener(&self, _bus: Bus) {}
    pub fn stop(&self) {}
}

pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}

pub fn autostart_enabled() -> bool {
    false
}

/// 所有显示器工作区（物理像素）。开发环境返回空，由调用方使用视口信息回退。
pub fn work_areas() -> Vec<PxRect> {
    Vec::new()
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    None
}

pub fn notify(kind: &NoteKind, title: &str, body: &str, _bus: &Bus) -> Result<(), String> {
    tracing::info!("[通知-开发模式] {kind:?} | {title} | {body}");
    Ok(())
}

pub fn show_fatal(msg: &str) {
    eprintln!("{msg}");
}
