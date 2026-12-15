//! Fleeting 流年 桌面客户端。二进制入口在 `main.rs`，其余模块作为库导出，
//! 以便 `examples/snapshot.rs` 在没有显示器的环境里离线渲染界面做验证。

pub mod app;
pub mod brand;
pub mod devshot;
pub mod events;
pub mod layout;
pub mod platform;
pub mod scheduler;
pub mod state;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod view;
