//! Fleeting 流年 核心领域逻辑：流程、任务、提醒、一键流转状态机、简报与格式化。
//! 本 crate 不依赖 GUI / 操作系统，所有时间都由调用方传入，便于测试。

pub mod brief;
pub mod error;
pub mod fmt;
pub mod model;
pub mod ops;
pub mod schedule;
pub mod settings;

pub use brief::{Brief, Urgent};
pub use error::CoreError;
pub use model::{Data, DoneEntry, DoneKind, Flow, Id, Reminder, Repeat, Step, Task};
pub use ops::{Feedback, FlowDraft, Postpone};
pub use settings::{DayPhase, Settings, ThemeMode, WinGeom};
