use chrono::{DateTime, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type Id = Uuid;

/// 流程中的一个步骤：名称 + 默认时长（分钟）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub minutes: u32,
}

impl Step {
    pub fn new(name: impl Into<String>, minutes: u32) -> Self {
        Self {
            name: name.into(),
            minutes,
        }
    }
}

/// 流程模板。修改/删除只影响之后新建的任务。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    pub id: Id,
    pub name: String,
    pub steps: Vec<Step>,
    pub created_at: DateTime<Utc>,
}

/// 流程任务。创建时保存步骤快照，之后不再受流程模板修改影响。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: Id,
    pub title: String,
    pub flow_id: Option<Id>,
    pub flow_name: String,
    pub steps: Vec<Step>,
    pub step_index: usize,
    pub due_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl Task {
    pub fn is_done(&self) -> bool {
        self.completed_at.is_some()
    }
    pub fn total_steps(&self) -> usize {
        self.steps.len()
    }
    pub fn current_step(&self) -> &Step {
        &self.steps[self.step_index.min(self.steps.len() - 1)]
    }
    pub fn next_step(&self) -> Option<&Step> {
        self.steps.get(self.step_index + 1)
    }
    pub fn is_last_step(&self) -> bool {
        self.step_index + 1 >= self.steps.len()
    }
    pub fn is_overdue(&self, now: DateTime<Utc>) -> bool {
        !self.is_done() && self.due_at < now
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    Once,
    Daily,
    Weekdays,
}

impl Repeat {
    pub const ALL: [Repeat; 3] = [Repeat::Once, Repeat::Daily, Repeat::Weekdays];
    pub fn label(self) -> &'static str {
        match self {
            Repeat::Once => "只提醒一次",
            Repeat::Daily => "每天",
            Repeat::Weekdays => "每个工作日",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Repeat::Once => "单次",
            Repeat::Daily => "每天",
            Repeat::Weekdays => "每个工作日",
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Repeat::Once => "once",
            Repeat::Daily => "daily",
            Repeat::Weekdays => "weekdays",
        }
    }
    pub fn parse(s: &str) -> Option<Repeat> {
        match s {
            "once" => Some(Repeat::Once),
            "daily" => Some(Repeat::Daily),
            "weekdays" => Some(Repeat::Weekdays),
            _ => None,
        }
    }
}

/// 普通提醒。`next_due` 是当前（或下一个）待处理的 occurrence。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: Id,
    pub title: String,
    pub time: NaiveTime,
    pub repeat: Repeat,
    pub next_due: DateTime<Utc>,
    /// 单次提醒完成时间；重复提醒永远为 None。
    pub done_at: Option<DateTime<Utc>>,
    /// 已经通知过的 occurrence，防止重复轰炸。
    pub notified_due: Option<DateTime<Utc>>,
    /// 「稍后 10 分钟」的再次提醒时刻。
    pub snooze_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// 完成记录的类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DoneKind {
    /// 流程任务完成了某一步（不是最后一步）。
    Step,
    /// 流程任务走完最后一步。
    Task,
    /// 提醒被处理。
    Reminder,
}

impl DoneKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DoneKind::Step => "step",
            DoneKind::Task => "task",
            DoneKind::Reminder => "reminder",
        }
    }
    pub fn parse(s: &str) -> Option<DoneKind> {
        match s {
            "step" => Some(DoneKind::Step),
            "task" => Some(DoneKind::Task),
            "reminder" => Some(DoneKind::Reminder),
            _ => None,
        }
    }
}

/// 一条完成记录，用于「回顾」。任务/提醒之后被删除，记录仍然保留。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoneEntry {
    pub id: Id,
    pub at: DateTime<Utc>,
    pub kind: DoneKind,
    /// 对应的任务或提醒 id。
    pub ref_id: Id,
    pub title: String,
    /// 补充说明：流程名 · 步骤名 / 重复方式。
    pub detail: String,
}

/// 所有可持久化的业务数据。撤销快照就是它的整体克隆。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Data {
    pub flows: Vec<Flow>,
    /// 进行中与已完成的任务都在这里，用 `completed_at` 区分。
    pub tasks: Vec<Task>,
    pub reminders: Vec<Reminder>,
    /// 完成记录（按时间追加）。
    pub done: Vec<DoneEntry>,
}
