//! 流年 Windows 后端服务。
//!
//! 所有业务逻辑都在 fleeting-core / fleeting-store / fleeting-service 中；
//! 本进程只负责三件事：
//! 1. 通过标准输入接收 UI 发来的 JSON 命令，通过标准输出返回结果；
//! 2. 每秒节拍：触发到点提醒、清理撤销/提示、跨天简报；
//! 3. 把状态变化主动推送给 UI（`event: snapshot` / `event: open-today`）。
//!
//! 协议使用 UTF-8 的一行一个 JSON（NDJSON）：
//! 请求：`{"id":"1","cmd":"advance_task","args":{"id":"..."}}`
//! 应答：`{"id":"1","ok":true,"data":{...}}` 或 `{"id":"1","ok":false,"error":"..."}`
//! 事件：`{"event":"snapshot","data":{...}}`

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use chrono::{NaiveDate, Utc};
use fleeting_core::{Id, Postpone, Repeat, WinGeom};
use fleeting_platform::{NotifyAction, Platform};
use fleeting_service::{
    AppState, FlowDraftInput, ReminderInput, ReminderPreviewView, SettingsInput, Snapshot,
};
use serde::Deserialize;
use serde_json::{json, Value};

enum Incoming {
    Line(String),
    Action(NotifyAction),
    Closed,
}

#[derive(Debug, Deserialize)]
struct Request {
    #[serde(default)]
    id: String,
    cmd: String,
    #[serde(default)]
    args: Value,
}

fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("FLEETING_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Fleeting")
}

fn init_logging(dir: &Path) -> tracing_appender::non_blocking::WorkerGuard {
    let log_dir = dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let appender = tracing_appender::rolling::daily(&log_dir, "fleeting-backend.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(writer)
        .try_init();
    guard
}

fn write_icon(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join("icon.png");
    if path.exists() {
        return Ok(path);
    }
    let size = 256u32;
    let rgba = fleeting_brand::render(size, 0);
    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, size, size);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, &buf).map_err(|e| e.to_string())?;
    Ok(path)
}

fn backup_db(dir: &Path) -> String {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut done = Vec::new();
    for suffix in ["", "-wal", "-shm"] {
        let src = dir.join(format!("fleeting.db{suffix}"));
        if src.exists() {
            let name = format!("fleeting.corrupt-{stamp}{suffix}");
            let dst = dir.join(&name);
            if std::fs::rename(&src, &dst).is_ok() {
                done.push(name);
            }
        }
    }
    if done.is_empty() {
        "fleeting.corrupt-备份".to_string()
    } else {
        done.join(" / ")
    }
}

fn try_open(dir: &Path, platform: Arc<dyn Platform>) -> Result<AppState, String> {
    let store = fleeting_store::Store::open(&dir.join("fleeting.db")).map_err(|e| e.to_string())?;
    AppState::new(store, platform, dir.to_path_buf(), None)
}

fn open_state(dir: &Path, platform: Arc<dyn Platform>) -> Result<AppState, String> {
    match try_open(dir, platform.clone()) {
        Ok(s) => Ok(s),
        Err(first) => {
            let backup = backup_db(dir);
            let msg = format!("原数据库无法读取，已备份为 {backup} 并新建空库（{first}）");
            tracing::error!("{msg}");
            match try_open(dir, platform) {
                Ok(mut s) => {
                    s.db_error = Some(msg);
                    Ok(s)
                }
                Err(second) => Err(format!("无法打开数据目录 {}：{second}", dir.display())),
            }
        }
    }
}

fn write_line<W: Write>(out: &mut W, value: &Value) {
    match serde_json::to_string(value) {
        Ok(line) => {
            if writeln!(out, "{line}").is_err() || out.flush().is_err() {
                tracing::warn!("写入标准输出失败，客户端可能已退出");
            }
        }
        Err(e) => tracing::error!("序列化协议消息失败：{e}"),
    }
}

fn emit_event<W: Write>(out: &mut W, event: &str, data: Value) {
    write_line(out, &json!({ "event": event, "data": data }));
}

fn emit_fatal(message: &str) {
    let mut out = BufWriter::new(std::io::stdout().lock());
    write_line(&mut out, &json!({ "event": "fatal", "message": message }));
}

fn snapshot_value(state: &AppState) -> Value {
    serde_json::to_value(state.snapshot()).unwrap_or(Value::Null)
}

/// 用于去重的指纹：忽略会每秒变化的字段，避免无意义的整棵状态树频繁推送。
fn fingerprint(snapshot: &Snapshot) -> Value {
    let mut v = serde_json::to_value(snapshot).unwrap_or(Value::Null);
    if let Some(obj) = v.as_object_mut() {
        obj.insert("nowMs".into(), json!(0));
        obj.insert("undoRemainingMs".into(), json!(0));
        if let Some(Value::Object(t)) = obj.get_mut("toast") {
            t.insert("remainingMs".into(), json!(0));
        }
        if let Some(Value::Array(ids)) = obj.get_mut("pulseIds") {
            ids.sort_by_key(|x| x.as_str().unwrap_or("").to_string());
        }
    }
    v
}

fn parse_id(raw: &str) -> Result<Id, String> {
    raw.parse().map_err(|_| "标识无效".to_string())
}

fn parse_args<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("参数错误：{e}"))
}

fn ok_snapshot(state: &AppState) -> Value {
    snapshot_value(state)
}

/// 处理一条命令，返回 `Ok(data)` 或 `Err(用户可读的消息)`。
fn handle_request(state: &mut AppState, req: &Request) -> Result<Value, String> {
    match req.cmd.as_str() {
        "get_snapshot" => Ok(ok_snapshot(state)),
        "advance_task" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let a: A = parse_args(&req.args)?;
            state.advance(parse_id(&a.id)?);
            Ok(ok_snapshot(state))
        }
        "postpone_task" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                kind: String,
            }
            let a: A = parse_args(&req.args)?;
            let kind = match a.kind.as_str() {
                "hour" => Postpone::OneHour,
                "tomorrow" => Postpone::TomorrowTen,
                "restart" => Postpone::Restart,
                _ => return Err("未知的延后方式".into()),
            };
            state.postpone(parse_id(&a.id)?, kind);
            Ok(ok_snapshot(state))
        }
        "restore_task" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let a: A = parse_args(&req.args)?;
            state.restore(parse_id(&a.id)?);
            Ok(ok_snapshot(state))
        }
        "delete_task" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let a: A = parse_args(&req.args)?;
            state.delete_task(parse_id(&a.id)?);
            Ok(ok_snapshot(state))
        }
        "create_task" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                title: String,
                flow_id: Option<String>,
            }
            let a: A = parse_args(&req.args)?;
            let flow = match a.flow_id {
                Some(s) if !s.is_empty() => Some(parse_id(&s)?),
                _ => None,
            };
            state
                .create_task(&a.title, flow)
                .map_err(|e| e.to_string())?;
            Ok(ok_snapshot(state))
        }
        "save_flow" => {
            let draft: FlowDraftInput = parse_args(&req.args)?;
            state
                .save_flow(&draft.into_draft())
                .map_err(|e| e.to_string())?;
            Ok(ok_snapshot(state))
        }
        "delete_flow" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let a: A = parse_args(&req.args)?;
            state.delete_flow(parse_id(&a.id)?);
            Ok(ok_snapshot(state))
        }
        "add_reminder" => {
            let input: ReminderInput = parse_args(&req.args)?;
            let time = input.time_value()?;
            let repeat =
                Repeat::parse(&input.repeat).ok_or_else(|| "未知的重复方式".to_string())?;
            match repeat {
                Repeat::Once => {
                    let date = input
                        .date
                        .as_deref()
                        .ok_or_else(|| "请选择提醒日期".to_string())?;
                    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d")
                        .map_err(|_| "日期格式不正确".to_string())?;
                    state
                        .add_reminder_on(&input.title, date, time)
                        .map_err(|e| e.to_string())?;
                }
                _ => state
                    .add_reminder(&input.title, time, repeat)
                    .map_err(|e| e.to_string())?,
            }
            Ok(ok_snapshot(state))
        }
        "complete_reminder" | "delete_reminder" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let a: A = parse_args(&req.args)?;
            let id = parse_id(&a.id)?;
            if req.cmd == "complete_reminder" {
                state.complete_reminder(id);
            } else {
                state.delete_reminder(id);
            }
            Ok(ok_snapshot(state))
        }
        "undo" => {
            state.undo();
            Ok(ok_snapshot(state))
        }
        "set_review_range" => {
            #[derive(Deserialize)]
            struct A {
                range: String,
            }
            let a: A = parse_args(&req.args)?;
            if !state.set_review_range(&a.range) {
                return Err("未知的回顾范围".into());
            }
            Ok(ok_snapshot(state))
        }
        "apply_settings" => {
            let input: SettingsInput = parse_args(&req.args)?;
            state.apply_settings(input)?;
            Ok(ok_snapshot(state))
        }
        "test_notification" => {
            let res = state.send_test_notification();
            match res {
                Ok(()) => state.info_toast("已发送测试通知", "稍等一两秒，在屏幕右下角查看"),
                Err(e) => state.error_toast(format!("通知发送失败：{e}")),
            }
            Ok(ok_snapshot(state))
        }
        "toggle_desktop_card" => {
            state.settings.desktop_card = !state.settings.desktop_card;
            let on = state.settings.desktop_card;
            state.save_settings();
            if on {
                state.info_toast("已显示桌面卡片", "拖动顶部可调整位置");
            } else {
                state.info_toast("已隐藏桌面卡片", "可以在设置或托盘菜单里重新打开");
            }
            Ok(ok_snapshot(state))
        }
        "preview_reminder" => {
            let input: ReminderInput = parse_args(&req.args)?;
            let preview: ReminderPreviewView = input.preview(Utc::now())?;
            serde_json::to_value(preview).map_err(|e| e.to_string())
        }
        "dismiss_brief" => {
            state.dismiss_brief();
            Ok(ok_snapshot(state))
        }
        "snooze_brief" => {
            state.snooze_brief();
            Ok(ok_snapshot(state))
        }
        "save_main_geometry" => {
            #[derive(Deserialize)]
            struct A {
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            }
            let a: A = parse_args(&req.args)?;
            state.save_main_geometry(WinGeom {
                x: a.x,
                y: a.y,
                w: a.w,
                h: a.h,
            });
            state.save_settings();
            Ok(Value::Null)
        }
        "save_card_pos" => {
            #[derive(Deserialize)]
            struct A {
                x: f32,
                y: f32,
            }
            let a: A = parse_args(&req.args)?;
            state.save_card_pos(a.x, a.y);
            state.save_settings();
            Ok(Value::Null)
        }
        other => Err(format!("未知命令：{other}")),
    }
}

fn main() {
    let dir = data_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("无法创建数据目录 {}：{e}", dir.display());
    }
    let _log_guard = init_logging(&dir);

    let args: Vec<String> = std::env::args().collect();
    let seed_demo = args.iter().any(|a| a == "--seed-demo");

    let (tx, rx) = mpsc::channel::<Incoming>();
    let action_tx = tx.clone();
    let platform = fleeting_platform::create(Arc::new(move |action| {
        let _ = action_tx.send(Incoming::Action(action));
    }));
    let icon_path = match write_icon(&dir) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("写应用图标失败：{e}");
            dir.join("icon.png")
        }
    };
    platform.init(&icon_path);

    let mut state = match open_state(&dir, platform) {
        Ok(s) => s,
        Err(msg) => {
            tracing::error!("{msg}");
            emit_fatal(&msg);
            std::process::exit(1);
        }
    };
    if seed_demo {
        state.seed_demo();
    }
    state.ensure_morning_brief();
    state.tick();

    let stdin_tx = tx.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut reader = BufReader::new(stdin.lock());
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let text = line.trim().to_string();
                    if !text.is_empty() && stdin_tx.send(Incoming::Line(text)).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    tracing::warn!("读取标准输入失败：{e}");
                    break;
                }
            }
        }
        let _ = stdin_tx.send(Incoming::Closed);
    });

    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    let mut last_fp = fingerprint(&state.snapshot());
    emit_event(&mut out, "snapshot", snapshot_value(&state));

    let mut last_tick = Instant::now();
    loop {
        let wait = Duration::from_secs(1).saturating_sub(last_tick.elapsed());
        match rx.recv_timeout(wait) {
            Ok(Incoming::Line(line)) => {
                let req: Request = match serde_json::from_str(&line) {
                    Ok(r) => r,
                    Err(e) => {
                        write_line(
                            &mut out,
                            &json!({ "id": "", "ok": false, "error": format!("协议错误：{e}") }),
                        );
                        continue;
                    }
                };
                let result = handle_request(&mut state, &req);
                match result {
                    Ok(data) => {
                        write_line(&mut out, &json!({ "id": req.id, "ok": true, "data": data }));
                        let snap = state.snapshot();
                        last_fp = fingerprint(&snap);
                    }
                    Err(error) => {
                        write_line(
                            &mut out,
                            &json!({ "id": req.id, "ok": false, "error": error }),
                        );
                    }
                }
            }
            Ok(Incoming::Action(action)) => match action {
                NotifyAction::OpenToday => {
                    emit_event(&mut out, "open-today", Value::Null);
                }
                NotifyAction::SnoozeBrief => {
                    state.snooze_brief();
                }
                NotifyAction::SnoozeReminders(ids) => {
                    state.snooze_reminders(&ids);
                }
            },
            Ok(Incoming::Closed) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if last_tick.elapsed() >= Duration::from_secs(1) {
            last_tick = Instant::now();
            state.tick();
            let snap = state.snapshot();
            let fp = fingerprint(&snap);
            if fp != last_fp {
                last_fp = fp;
                emit_event(&mut out, "snapshot", snapshot_value(&state));
            }
        }
    }

    state.save_settings();
    tracing::info!("后端服务退出");
}
