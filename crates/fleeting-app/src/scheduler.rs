//! 后台调度线程：固定节拍唤醒 UI，由状态层判断提醒/简报是否到点。
//! 到点判断是无状态的（依赖持久化的 notified_due），所以睡眠/关机后恢复也不会漏发或重复。

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::events::{Bus, UiEvent};

pub struct Scheduler {
    stop: Option<Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

impl Scheduler {
    pub fn start(bus: Bus, interval: Duration) -> Scheduler {
        let (tx, rx) = channel::<()>();
        let handle = std::thread::Builder::new()
            .name("fleeting-scheduler".into())
            .spawn(move || {
                tracing::info!("调度线程已启动，节拍 {:?}", interval);
                while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(interval) {
                    bus.send(UiEvent::Tick);
                }
                tracing::info!("调度线程已停止");
            })
            .ok();
        Scheduler {
            stop: Some(tx),
            handle,
        }
    }

    pub fn stop(&mut self) {
        self.stop.take(); // 关闭发送端，线程立即从 recv_timeout 返回
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.stop();
    }
}
