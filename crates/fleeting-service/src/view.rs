//! 从业务状态派生各窗口共用的只读视图模型（DTO）。

use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, Utc};
use fleeting_core::schedule::local_date;
use fleeting_core::{fmt, Data, DoneKind, Id};
use serde::Serialize;

use crate::state::{now, AppState, ToastKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewRange {
    Today,
    Yesterday,
    Week,
    Month,
    All,
}

impl ReviewRange {
    pub const LIST: [ReviewRange; 5] = [
        ReviewRange::Today,
        ReviewRange::Yesterday,
        ReviewRange::Week,
        ReviewRange::Month,
        ReviewRange::All,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ReviewRange::Today => "today",
            ReviewRange::Yesterday => "yesterday",
            ReviewRange::Week => "week",
            ReviewRange::Month => "month",
            ReviewRange::All => "all",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::LIST.into_iter().find(|r| r.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            ReviewRange::Today => "今天",
            ReviewRange::Yesterday => "昨天",
            ReviewRange::Week => "最近 7 天",
            ReviewRange::Month => "最近 30 天",
            ReviewRange::All => "全部",
        }
    }

    pub fn since(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            ReviewRange::Today => Some(today),
            ReviewRange::Yesterday => today.pred_opt(),
            ReviewRange::Week => Some(today - ChronoDuration::days(6)),
            ReviewRange::Month => Some(today - ChronoDuration::days(29)),
            ReviewRange::All => None,
        }
    }

    pub fn contains(self, day: NaiveDate, today: NaiveDate) -> bool {
        match self {
            ReviewRange::Today => day == today,
            ReviewRange::Yesterday => Some(day) == today.pred_opt(),
            ReviewRange::Week => day >= today - ChronoDuration::days(6) && day <= today,
            ReviewRange::Month => day >= today - ChronoDuration::days(29) && day <= today,
            ReviewRange::All => day <= today,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextView {
    pub name: String,
    pub duration_label: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    pub id: Id,
    pub title: String,
    pub flow_name: String,
    pub step_no: usize,
    pub step_total: usize,
    pub step_name: String,
    pub next: Option<NextView>,
    pub due_label: String,
    pub remaining: String,
    pub overdue_short: String,
    pub overdue: bool,
    /// 1-based 优先级：P1/P2/P3…
    pub priority: usize,
    pub due_at_ms: i64,
    pub pulse: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderView {
    pub id: Id,
    pub title: String,
    pub time_label: String,
    pub repeat_label: &'static str,
    pub repeat_key: &'static str,
    pub passed: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneView {
    pub id: Id,
    pub title: String,
    pub flow_name: String,
    pub steps: usize,
    pub completed_label: String,
    pub completed_at_ms: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodayView {
    pub date_key: String,
    pub date_label: String,
    /// `3 件要推进 · 2 条提醒 · 1 个已超时`
    pub summary: String,
    pub task_count: usize,
    pub reminder_count: usize,
    pub overdue_count: usize,
    pub tasks: Vec<TaskView>,
    pub reminders: Vec<ReminderView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllView {
    pub active: Vec<TaskView>,
    pub done: Vec<DoneView>,
    pub done_count: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewEntryView {
    pub id: Id,
    pub time_label: String,
    /// task | step | reminder
    pub kind: &'static str,
    pub kind_label: &'static str,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDayView {
    pub date_key: String,
    pub label: String,
    pub count: usize,
    pub entries: Vec<ReviewEntryView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRangeView {
    pub key: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    pub range: &'static str,
    pub range_label: &'static str,
    pub ranges: Vec<ReviewRangeView>,
    pub days: Vec<ReviewDayView>,
    pub summary: String,
    pub empty: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowStepView {
    pub name: String,
    pub minutes: u32,
    pub duration_label: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowView {
    pub id: Id,
    pub name: String,
    pub steps: Vec<FlowStepView>,
    pub used: usize,
    pub total_minutes: u32,
    pub meta: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastView {
    pub id: u64,
    pub title: String,
    pub detail: String,
    /// info | error
    pub kind: &'static str,
    pub undoable: bool,
    pub remaining_ms: i64,
    pub ttl_ms: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub app_name: String,
    pub version: String,
    pub now_ms: i64,
    pub data_dir: String,
    pub db_path: String,
    pub db_error: Option<String>,
    pub settings: crate::types::SettingsView,
    /// 当前生效配色：dawn | day | dusk | night
    pub phase: &'static str,
    pub brief_banner: Option<String>,
    pub today: TodayView,
    pub all: AllView,
    pub review: ReviewView,
    pub flows: Vec<FlowView>,
    pub toast: Option<ToastView>,
    pub can_undo: bool,
    pub undo_remaining_ms: i64,
    pub pulse_ids: Vec<Id>,
    pub tray_count: usize,
    pub desktop_card: bool,
    pub card_topmost: bool,
}

fn task_view(
    t: &fleeting_core::Task,
    priority: usize,
    now: DateTime<Utc>,
    pulse: bool,
) -> TaskView {
    let step = t.current_step();
    TaskView {
        id: t.id,
        title: t.title.clone(),
        flow_name: t.flow_name.clone(),
        step_no: t.step_index + 1,
        step_total: t.total_steps(),
        step_name: step.name.clone(),
        next: t.next_step().map(|s| NextView {
            name: s.name.clone(),
            duration_label: fmt::duration(s.minutes),
        }),
        due_label: fmt::due_label(t.due_at, now, &Local),
        remaining: fmt::remaining(t.due_at, now),
        overdue_short: fmt::overdue_short(t.due_at, now),
        overdue: t.is_overdue(now),
        priority,
        due_at_ms: t.due_at.timestamp_millis(),
        pulse,
    }
}

fn build_tasks(state: &AppState, now: DateTime<Utc>) -> Vec<TaskView> {
    state
        .data
        .active_tasks()
        .into_iter()
        .enumerate()
        .map(|(i, t)| task_view(t, i + 1, now, state.pulse.contains_key(&t.id)))
        .collect()
}

fn build_done(state: &AppState, now: DateTime<Utc>) -> Vec<DoneView> {
    state
        .data
        .completed_tasks()
        .into_iter()
        .map(|t| DoneView {
            id: t.id,
            title: t.title.clone(),
            flow_name: t.flow_name.clone(),
            steps: t.total_steps(),
            completed_label: t
                .completed_at
                .map(|c| fmt::due_label(c, now, &Local))
                .unwrap_or_default(),
            completed_at_ms: t.completed_at.map(|c| c.timestamp_millis()).unwrap_or(0),
        })
        .collect()
}

fn build_today(state: &AppState, now: DateTime<Utc>) -> TodayView {
    let tasks = build_tasks(state, now);
    let reminders: Vec<ReminderView> = state
        .data
        .today_reminders(now, &Local)
        .into_iter()
        .map(|r| ReminderView {
            id: r.id,
            title: r.title.clone(),
            time_label: if local_date(r.next_due, &Local) == state.today() {
                fmt::hhmm(r.next_due, &Local)
            } else {
                fmt::due_label(r.next_due, now, &Local)
            },
            repeat_label: r.repeat.short(),
            repeat_key: r.repeat.as_str(),
            passed: r.next_due <= now,
        })
        .collect();
    let overdue = tasks.iter().filter(|t| t.overdue).count();
    let mut summary = format!("{} 件要推进 · {} 条提醒", tasks.len(), reminders.len());
    if overdue > 0 {
        summary.push_str(&format!(" · {} 个已超时", overdue));
    }
    TodayView {
        date_key: state.today().format("%Y-%m-%d").to_string(),
        date_label: fmt::date_with_weekday(state.today()),
        summary,
        task_count: tasks.len(),
        reminder_count: reminders.len(),
        overdue_count: overdue,
        tasks,
        reminders,
    }
}

pub fn build_review(state: &AppState, now: DateTime<Utc>) -> ReviewView {
    let today = local_date(now, &Local);
    let range = state.review_range;
    let mut days = state.data.done_by_day(&Local, range.since(today));
    days.retain(|(d, _)| range.contains(*d, today));
    let (mut tasks, mut steps, mut rems) = (0usize, 0usize, 0usize);
    for e in days.iter().flat_map(|(_, v)| v.iter()) {
        match e.kind {
            DoneKind::Task => tasks += 1,
            DoneKind::Step => steps += 1,
            DoneKind::Reminder => rems += 1,
        }
    }
    let empty = days.is_empty();
    let view_days: Vec<ReviewDayView> = days
        .into_iter()
        .map(|(day, entries)| {
            let name = if day == today {
                "今天".to_string()
            } else if Some(day) == today.pred_opt() {
                "昨天".to_string()
            } else {
                String::new()
            };
            let label = if name.is_empty() {
                fmt::date_with_weekday(day)
            } else {
                format!("{} · {}", name, fmt::date_with_weekday(day))
            };
            ReviewDayView {
                date_key: day.format("%Y-%m-%d").to_string(),
                label,
                count: entries.len(),
                entries: entries
                    .into_iter()
                    .map(|e| {
                        let (kind, kind_label) = match e.kind {
                            DoneKind::Task => ("task", "走完流程"),
                            DoneKind::Step => ("step", "推进一步"),
                            DoneKind::Reminder => ("reminder", "提醒"),
                        };
                        ReviewEntryView {
                            id: e.id,
                            time_label: fmt::hhmm(e.at, &Local),
                            kind,
                            kind_label,
                            title: e.title.clone(),
                            detail: e.detail.clone(),
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let summary = if empty {
        String::new()
    } else {
        format!(
            "{} · 共 {} 天有记录 · 走完流程 {} 个 · 推进步骤 {} 次 · 处理提醒 {} 个",
            range.label(),
            view_days.len(),
            tasks,
            steps,
            rems
        )
    };
    ReviewView {
        range: range.key(),
        range_label: range.label(),
        ranges: ReviewRange::LIST
            .iter()
            .map(|r| ReviewRangeView {
                key: r.key(),
                label: r.label(),
            })
            .collect(),
        days: view_days,
        summary,
        empty,
    }
}

fn build_flows(state: &AppState) -> Vec<FlowView> {
    state
        .data
        .flows
        .iter()
        .map(|f| {
            let used = state.data.tasks_in_flow(f.id);
            let total: u32 = f.steps.iter().map(|s| s.minutes).sum();
            FlowView {
                id: f.id,
                name: f.name.clone(),
                steps: f
                    .steps
                    .iter()
                    .map(|s| FlowStepView {
                        name: s.name.clone(),
                        minutes: s.minutes,
                        duration_label: fmt::duration(s.minutes),
                    })
                    .collect(),
                used,
                total_minutes: total,
                meta: format!(
                    "{} 个任务在用 · 共 {} 步 · 总时长 {}",
                    used,
                    f.steps.len(),
                    fmt::duration(total)
                ),
            }
        })
        .collect()
}

fn phase_key(p: fleeting_core::DayPhase) -> &'static str {
    match p {
        fleeting_core::DayPhase::Dawn => "dawn",
        fleeting_core::DayPhase::Day => "day",
        fleeting_core::DayPhase::Dusk => "dusk",
        fleeting_core::DayPhase::Night => "night",
    }
}

pub fn build_snapshot(state: &AppState) -> Snapshot {
    let n = now();
    let phase = state.phase();
    let today = build_today(state, n);
    let done = build_done(state, n);
    let tasks = today.tasks.clone();
    let brief_banner = if state.brief_visible() {
        Some(
            state
                .brief_now()
                .banner(fleeting_core::brief::local_hour(n, &Local)),
        )
    } else {
        None
    };
    let toast = state.toast.as_ref().map(|t| ToastView {
        id: t.id,
        title: t.title.clone(),
        detail: t.detail.clone(),
        kind: match t.kind {
            ToastKind::Info => "info",
            ToastKind::Error => "error",
        },
        undoable: t.undoable && state.can_undo(),
        remaining_ms: t.remaining_ms(),
        ttl_ms: (t.ttl.as_secs_f64() * 1000.0) as i64,
    });
    Snapshot {
        app_name: fleeting_platform::APP_NAME.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        now_ms: n.timestamp_millis(),
        data_dir: state.data_dir.display().to_string(),
        db_path: state.db_path().display().to_string(),
        db_error: state.db_error.clone(),
        settings: state.settings_view(),
        phase: phase_key(phase),
        brief_banner,
        today: today.clone(),
        all: AllView {
            active: tasks,
            done_count: done.len(),
            done,
        },
        review: build_review(state, n),
        flows: build_flows(state),
        toast,
        can_undo: state.can_undo(),
        undo_remaining_ms: state.undo_remaining_ms(),
        pulse_ids: state.pulse.keys().copied().collect(),
        tray_count: today.task_count,
        desktop_card: state.settings.desktop_card,
        card_topmost: state.settings.card_topmost,
    }
}

#[allow(dead_code)]
fn _assert_data(_: &Data) {}
