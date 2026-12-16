//! 前端与服务层之间传输的数据结构（camelCase JSON）。

use chrono::NaiveTime;
use fleeting_core::{DayPhase, FlowDraft, Step, ThemeMode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometryView {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPositionView {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub autostart: bool,
    pub morning_brief: bool,
    pub notifications: bool,
    pub close_to_tray: bool,
    pub desktop_card: bool,
    pub card_topmost: bool,
    /// auto | dawn | day | dusk | night
    pub theme: String,
    pub phase_label: String,
    pub phase_key: String,
    /// 主窗口上次位置/大小（逻辑像素）。
    pub main_window: Option<WindowGeometryView>,
    /// 桌面卡片上次位置（物理像素，与 WinUI AppWindow.Position 一致）。
    pub card_pos: Option<CardPositionView>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInput {
    pub autostart: bool,
    pub morning_brief: bool,
    pub notifications: bool,
    pub close_to_tray: bool,
    pub desktop_card: bool,
    pub card_topmost: bool,
    pub theme: String,
}

impl SettingsInput {
    pub fn theme_mode(&self) -> ThemeMode {
        match self.theme.as_str() {
            "dawn" => ThemeMode::Fixed(DayPhase::Dawn),
            "day" => ThemeMode::Fixed(DayPhase::Day),
            "dusk" => ThemeMode::Fixed(DayPhase::Dusk),
            "night" => ThemeMode::Fixed(DayPhase::Night),
            _ => ThemeMode::Auto,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepInput {
    pub name: String,
    pub minutes: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowDraftInput {
    pub id: Option<String>,
    pub name: String,
    pub steps: Vec<StepInput>,
}

impl FlowDraftInput {
    pub fn into_draft(self) -> FlowDraft {
        FlowDraft {
            id: self.id.and_then(|s| s.parse().ok()),
            name: self.name,
            steps: self
                .steps
                .into_iter()
                .map(|s| Step::new(s.name, s.minutes))
                .collect(),
        }
    }
}

/// 提醒表单提交内容。
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderInput {
    pub title: String,
    /// once | daily | weekdays
    pub repeat: String,
    /// once 时的本地日期 `YYYY-MM-DD`；重复提醒忽略。
    pub date: Option<String>,
    /// 本地时间 `HH:MM`。
    pub time: String,
}

impl ReminderInput {
    pub fn time_value(&self) -> Result<NaiveTime, String> {
        NaiveTime::parse_from_str(&self.time, "%H:%M")
            .map_err(|_| "时间格式不正确，请重新选择".to_string())
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderPreviewView {
    pub text: String,
    pub valid: bool,
}

impl ReminderInput {
    /// 表单预览：由 Rust 统一计算“下次提醒 / 已过期”。
    pub fn preview(
        &self,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<ReminderPreviewView, String> {
        use chrono::{Local, NaiveDate, NaiveTime};
        use fleeting_core::fmt::due_label;
        use fleeting_core::{ops::next_reminder_time, schedule::at_local, Repeat};

        let tz = Local;
        let time: NaiveTime = self.time_value()?;
        match Repeat::parse(&self.repeat).ok_or_else(|| "重复方式不正确".to_string())? {
            Repeat::Once => {
                let date = self
                    .date
                    .as_deref()
                    .ok_or_else(|| "请选择提醒日期".to_string())?;
                let date: NaiveDate = NaiveDate::parse_from_str(date, "%Y-%m-%d")
                    .map_err(|_| "日期格式不正确".to_string())?;
                let due = at_local(date, time, &tz);
                if due <= now {
                    Ok(ReminderPreviewView {
                        text: "这个时间已经过了，请选之后的时间".into(),
                        valid: false,
                    })
                } else {
                    Ok(ReminderPreviewView {
                        text: format!("将在 {} 提醒", due_label(due, now, &tz)),
                        valid: true,
                    })
                }
            }
            repeat => {
                let due = next_reminder_time(time, repeat, now, &tz);
                Ok(ReminderPreviewView {
                    text: format!("下次提醒：{}", due_label(due, now, &tz)),
                    valid: true,
                })
            }
        }
    }
}
