//! 应用服务层：所有业务状态与重逻辑都在这里。
//! 界面层（Windows 端 WinUI 3 通过 `fleeting-backend` 的 NDJSON 协议）只调用本 crate 并展示 [`Snapshot`]。

pub mod state;
pub mod types;
pub mod view;

pub use state::{AppState, ServiceError};
pub use types::*;
pub use view::*;
