//! 跨线程事件总线：托盘、调度线程、通知回调、单实例激活都通过它唤醒 UI。

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};

use eframe::egui;
use fleeting_core::Id;

#[derive(Debug, Clone)]
pub enum UiEvent {
    /// 调度线程节拍
    Tick,
    /// 打开主窗口并回到「今天」
    OpenToday,
    /// 仅打开主窗口
    OpenMain,
    /// 托盘左键单击：切换托盘卡片
    TrayToggle,
    ToggleDesktopCard,
    Quit,
    /// 提醒通知上的「稍后 10 分钟」
    SnoozeReminders(Vec<Id>),
    /// 简报通知上的「稍后 10 分钟」
    SnoozeBrief,
}

#[derive(Clone)]
pub struct Bus {
    tx: Sender<UiEvent>,
    ctx: Arc<OnceLock<egui::Context>>,
}

impl Bus {
    pub fn new() -> (Bus, Receiver<UiEvent>) {
        let (tx, rx) = channel();
        (
            Bus {
                tx,
                ctx: Arc::new(OnceLock::new()),
            },
            rx,
        )
    }

    /// eframe 创建完成后调用一次，之后 `send` 会唤醒所有窗口重绘。
    pub fn attach(&self, ctx: egui::Context) {
        let _ = self.ctx.set(ctx);
    }

    pub fn send(&self, ev: UiEvent) {
        let _ = self.tx.send(ev);
        if let Some(ctx) = self.ctx.get() {
            ctx.request_repaint();
        }
    }
}
