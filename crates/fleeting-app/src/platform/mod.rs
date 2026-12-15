//! 平台相关能力。Windows 为真实实现；其他平台仅提供开发用的降级实现。

use fleeting_core::Id;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;

/// 物理像素矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PxRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// 通知类型，决定通知上的动作按钮。
#[derive(Clone, Debug)]
pub enum NoteKind {
    Brief,
    Reminders(Vec<Id>),
}

pub const APP_ID: &str = "Jgao.Fleeting.Liunian";
pub const APP_NAME: &str = "Fleeting 流年";
