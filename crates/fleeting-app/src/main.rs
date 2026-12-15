#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use eframe::egui;
use fleeting_app::{app, brand, events, platform, state};
use fleeting_store::Store;

fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("FLEETING_DATA_DIR") {
        return PathBuf::from(d);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Fleeting")
}

fn init_logging(dir: &std::path::Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let logs = dir.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("fleeting")
        .filename_suffix("log")
        .max_log_files(14)
        .build(&logs)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .init();
    std::panic::set_hook(Box::new(|info| {
        tracing::error!("程序异常：{info}");
    }));
    Some(guard)
}

/// 打开数据库并加载状态；损坏时先把旧文件备份再新建，绝不静默覆盖用户数据。
fn open_state(path: &std::path::Path, bus: &events::Bus) -> Result<state::AppState, String> {
    let try_open = || -> Result<state::AppState, String> {
        let store = Store::open(path).map_err(|e| e.to_string())?;
        state::AppState::new(store, bus.clone(), None)
    };
    match try_open() {
        Ok(s) => Ok(s),
        Err(e) => {
            tracing::error!("打开数据库失败：{e}");
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let backup = path.with_extension(format!("corrupt-{stamp}"));
            if path.exists() && std::fs::rename(path, &backup).is_ok() {
                tracing::warn!("已将损坏的数据库备份到 {}", backup.display());
                let store = Store::open(path).map_err(|e| e.to_string())?;
                let msg = format!("数据库无法读取（{e}），旧文件已备份为 {}", backup.display());
                state::AppState::new(store, bus.clone(), Some(msg))
            } else {
                Err(e)
            }
        }
    }
}

fn write_icon_png(path: &std::path::Path) {
    let rgba = brand::render(256, 0);
    if let Ok(file) = std::fs::File::create(path) {
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 256, 256);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() {
            let _ = w.write_image_data(&rgba);
        }
    }
}

fn main() -> eframe::Result {
    let autostart_launch = std::env::args().any(|a| a == "--autostart");
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _log_guard = init_logging(&dir);
    tracing::info!(
        "Fleeting 流年 v{} 启动，autostart={autostart_launch}",
        env!("CARGO_PKG_VERSION")
    );

    // 单实例：已有实例时通知它回到「今天」，本进程直接退出。
    let Some(instance) = platform::acquire_single_instance() else {
        tracing::info!("检测到已有实例，已请求其显示主窗口");
        return Ok(());
    };

    let icon_png = dir.join("icon.png");
    write_icon_png(&icon_png);
    platform::init_process(&icon_png);

    let db_path = dir.join("fleeting.db");
    let (bus, rx) = events::Bus::new();
    let state = match open_state(&db_path, &bus) {
        Ok(mut s) => {
            if std::env::args().any(|a| a == "--seed-demo") {
                s.seed_demo();
            }
            s
        }
        Err(e) => {
            tracing::error!("无法启动：{e}");
            eprintln!("Fleeting 无法打开数据库：{e}");
            return Ok(());
        }
    };

    // 根 viewport 是不可见的 1×1 宿主窗口，见 app.rs。
    let host = egui::ViewportBuilder::default()
        .with_title("Fleeting")
        .with_inner_size([1.0, 1.0])
        .with_position([0.0, 0.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false)
        .with_mouse_passthrough(true);
    let options = eframe::NativeOptions {
        viewport: host,
        ..Default::default()
    };
    let db_display = db_path.display().to_string();
    let result = eframe::run_native(
        "Fleeting 流年",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::FleetingApp::new(
                cc,
                state,
                rx,
                bus,
                Some(instance),
                autostart_launch,
                db_display,
            )))
        }),
    );
    if let Err(e) = &result {
        // 图形初始化失败（例如显卡驱动不支持 OpenGL）：写日志并给出可见提示，而不是静默退出。
        tracing::error!("界面启动失败：{e}");
        platform::show_fatal(&format!(
            "Fleeting 流年 无法启动界面：\n{e}\n\n常见原因：显卡驱动过旧或在不支持 OpenGL 的虚拟机里运行。请更新显卡驱动后重试。日志目录：{}",
            dir.join("logs").display()
        ));
    }
    result
}
