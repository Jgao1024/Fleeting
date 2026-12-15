//! 从业务状态派生出各窗口共用的只读视图模型。

use chrono::{DateTime, Local, NaiveDate, Utc};
use fleeting_core::fmt;
use fleeting_core::Id;

use crate::state::{now, AppState};

#[derive(Clone, Debug)]
pub struct TaskView {
    pub id: Id,
    pub title: String,
    pub flow_name: String,
    pub step_no: usize,
    pub step_total: usize,
    pub step_name: String,
    /// 下一步名称与时长（分钟）；`None` 表示当前是最后一步。
    pub next: Option<(String, u32)>,
    pub due_label: String,
    pub remaining: String,
    pub overdue_short: String,
    pub overdue: bool,
    /// 1-based 优先级：P1/P2/P3…
    pub priority: usize,
}

#[derive(Clone, Debug)]
pub struct ReminderView {
    pub id: Id,
    pub title: String,
    pub time_label: String,
    pub repeat_label: &'static str,
    /// 已经过了提醒时间（今天或更早）
    pub passed: bool,
}

#[derive(Clone, Debug)]
pub struct DoneView {
    pub id: Id,
    pub title: String,
    pub flow_name: String,
    pub steps: usize,
    pub completed_label: String,
}

#[derive(Clone, Debug)]
pub struct Today {
    pub date: NaiveDate,
    pub tasks: Vec<TaskView>,
    pub reminders: Vec<ReminderView>,
    pub overdue: usize,
}

fn task_view(t: &fleeting_core::Task, priority: usize, now: DateTime<Utc>) -> TaskView {
    let step = t.current_step();
    TaskView {
        id: t.id,
        title: t.title.clone(),
        flow_name: t.flow_name.clone(),
        step_no: t.step_index + 1,
        step_total: t.total_steps(),
        step_name: step.name.clone(),
        next: t.next_step().map(|s| (s.name.clone(), s.minutes)),
        due_label: fmt::due_label(t.due_at, now, &Local),
        remaining: fmt::remaining(t.due_at, now),
        overdue_short: fmt::overdue_short(t.due_at, now),
        overdue: t.is_overdue(now),
        priority,
    }
}

pub fn build_today(state: &AppState) -> Today {
    let n = now();
    let tasks: Vec<TaskView> = state
        .data
        .active_tasks()
        .into_iter()
        .enumerate()
        .map(|(i, t)| task_view(t, i + 1, n))
        .collect();
    let reminders = state
        .data
        .today_reminders(n, &Local)
        .into_iter()
        .map(|r| ReminderView {
            id: r.id,
            title: r.title.clone(),
            time_label: if fleeting_core::schedule::local_date(r.next_due, &Local) == state.today()
            {
                fmt::hhmm(r.next_due, &Local)
            } else {
                fmt::due_label(r.next_due, n, &Local)
            },
            repeat_label: r.repeat.short(),
            passed: r.next_due <= n,
        })
        .collect();
    Today {
        date: state.today(),
        overdue: tasks.iter().filter(|t| t.overdue).count(),
        tasks,
        reminders,
    }
}

pub fn build_done(state: &AppState) -> Vec<DoneView> {
    let n = now();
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
                .map(|c| fmt::due_label(c, n, &Local))
                .unwrap_or_default(),
        })
        .collect()
}
