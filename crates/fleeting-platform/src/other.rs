//! 非 Windows 平台（macOS / Linux 开发环境）的降级实现。
//!
//! macOS 正式支持时，将本模块替换为 `mac.rs`（UserNotifications / LaunchAgents /
//! NSScreen 工作区）即可，上层接口保持不变。

use std::path::Path;

use crate::{NoteKind, Platform, PxRect};

pub struct FallbackPlatform;

impl Platform for FallbackPlatform {
    fn init(&self, _icon_png: &Path) {}

    fn set_autostart(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }

    fn autostart_enabled(&self) -> bool {
        false
    }

    fn notify(&self, kind: &NoteKind, title: &str, body: &str) -> Result<(), String> {
        tracing::info!("[通知-非 Windows 开发模式] {kind:?} | {title} | {body}");
        Ok(())
    }

    fn work_areas(&self) -> Vec<PxRect> {
        Vec::new()
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        None
    }
}
