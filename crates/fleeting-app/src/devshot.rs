//! 开发辅助：设置环境变量 `FLEETING_SHOT_DIR` 后，各窗口会在启动 2.5 秒后把自己截图成 PNG。
//! 仅用于在没有屏幕录制权限的机器上做界面验证，正常使用不会触发。

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, ScreenshotCallback, ViewportCommand};

pub struct Shot {
    dir: Option<PathBuf>,
    start: Instant,
    requested: HashSet<String>,
}

impl Default for Shot {
    fn default() -> Self {
        Self::new()
    }
}

impl Shot {
    pub fn new() -> Self {
        Self {
            dir: std::env::var_os("FLEETING_SHOT_DIR").map(PathBuf::from),
            start: Instant::now(),
            requested: HashSet::new(),
        }
    }

    /// 在某个 viewport 的回调里调用。
    pub fn tick(&mut self, ui: &egui::Ui, name: &str) {
        let Some(dir) = self.dir.clone() else { return };
        let ctx = ui.ctx();
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
        if self.start.elapsed().as_secs_f32() > 2.5 && self.requested.insert(name.to_string()) {
            let name = name.to_string();
            tracing::info!("截图请求：{name}");
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(
                move |image| {
                    tracing::info!("截图完成：{name}");
                    let [w, h] = image.resolution();
                    if let Ok(f) = std::fs::File::create(dir.join(format!("{name}.png"))) {
                        let mut enc =
                            png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        if let Ok(mut wr) = enc.write_header() {
                            let bytes: Vec<u8> =
                                image.pixels().iter().flat_map(|c| c.to_array()).collect();
                            let _ = wr.write_image_data(&bytes);
                        }
                    }
                },
            )));
        }
    }
}
