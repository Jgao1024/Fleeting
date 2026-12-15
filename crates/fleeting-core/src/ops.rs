//! 业务动作：一键流转、改期、流程/提醒增删改。全部是 `Data` 上的纯函数式变更，
//! 调用方负责在变更前克隆快照（撤销）以及变更后持久化。

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use uuid::Uuid;

use crate::error::CoreError;
use crate::fmt;
use crate::model::{Data, DoneEntry, DoneKind, Flow, Id, Reminder, Repeat, Step, Task};
use crate::schedule::{at_local, local_date, next_occurrence_after, start_of_day, tomorrow_at};

/// 操作结果文案，用于 toast（标题 + 副文案）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub title: String,
    pub detail: String,
}

impl Feedback {
    fn new(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Postpone {
    /// 延后 1 小时（以 max(due, now) 为基准）
    OneHour,
    /// 改到明天 10:00（本地时区）
    TomorrowTen,
    /// 按当前步骤默认时长重新计时
    Restart,
}

/// 流程编辑草稿。`id == None` 表示新建。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowDraft {
    pub id: Option<Id>,
    pub name: String,
    pub steps: Vec<Step>,
}

impl FlowDraft {
    pub fn blank() -> Self {
        Self {
            id: None,
            name: String::new(),
            steps: vec![Step::new("", 1440)],
        }
    }
    pub fn from_flow(f: &Flow) -> Self {
        Self {
            id: Some(f.id),
            name: f.name.clone(),
            steps: f.steps.clone(),
        }
    }
    /// 校验：名称非空、至少一步、每步名称非空、时长 > 0。
    pub fn validate(&self) -> Result<(), CoreError> {
        validate_flow(&self.name, &self.steps)
    }
}

fn validate_flow(name: &str, steps: &[Step]) -> Result<(), CoreError> {
    if name.trim().is_empty() {
        return Err(CoreError::FlowNameEmpty);
    }
    if steps.is_empty() {
        return Err(CoreError::NoSteps);
    }
    for (i, s) in steps.iter().enumerate() {
        if s.name.trim().is_empty() {
            return Err(CoreError::StepNameEmpty(i + 1));
        }
        if s.minutes == 0 {
            return Err(CoreError::StepDuration(i + 1));
        }
    }
    Ok(())
}

impl Data {
    // ---------- 查询 ----------

    pub fn flow(&self, id: Id) -> Option<&Flow> {
        self.flows.iter().find(|f| f.id == id)
    }

    /// 进行中的任务，按到期时间升序（超时的自然排在最前）。P1/P2/P3 即序号 + 1。
    pub fn active_tasks(&self) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.iter().filter(|t| !t.is_done()).collect();
        v.sort_by(|a, b| {
            a.due_at
                .cmp(&b.due_at)
                .then(a.created_at.cmp(&b.created_at))
                .then(a.id.cmp(&b.id))
        });
        v
    }

    pub fn active_count(&self) -> usize {
        self.tasks.iter().filter(|t| !t.is_done()).count()
    }

    pub fn overdue_count(&self, now: DateTime<Utc>) -> usize {
        self.tasks.iter().filter(|t| t.is_overdue(now)).count()
    }

    /// 已完成任务，最近完成的在前。
    pub fn completed_tasks(&self) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.iter().filter(|t| t.is_done()).collect();
        v.sort_by_key(|t| std::cmp::Reverse(t.completed_at));
        v
    }

    /// 完成记录按本地日期分组，最近的一天在前，同一天内按时间倒序。
    /// `since` 为 `Some(日期)` 时只返回该日期（含）之后的记录。
    pub fn done_by_day<Tz: TimeZone>(
        &self,
        tz: &Tz,
        since: Option<NaiveDate>,
    ) -> Vec<(NaiveDate, Vec<&DoneEntry>)> {
        let mut v: Vec<&DoneEntry> = self.done.iter().collect();
        v.sort_by_key(|e| std::cmp::Reverse((e.at, e.id)));
        let mut out: Vec<(NaiveDate, Vec<&DoneEntry>)> = Vec::new();
        for e in v {
            let d = local_date(e.at, tz);
            if since.is_some_and(|s| d < s) {
                continue;
            }
            match out.last_mut() {
                Some((day, list)) if *day == d => list.push(e),
                _ => out.push((d, vec![e])),
            }
        }
        out
    }

    pub fn tasks_in_flow(&self, flow_id: Id) -> usize {
        self.tasks
            .iter()
            .filter(|t| !t.is_done() && t.flow_id == Some(flow_id))
            .count()
    }

    /// 今日需要处理的提醒：未完成，且下一次 occurrence 在今天或更早。
    pub fn today_reminders<Tz: TimeZone>(&self, now: DateTime<Utc>, tz: &Tz) -> Vec<&Reminder> {
        let today = local_date(now, tz);
        let mut v: Vec<&Reminder> = self
            .reminders
            .iter()
            .filter(|r| r.done_at.is_none() && local_date(r.next_due, tz) <= today)
            .collect();
        v.sort_by_key(|r| (r.next_due, r.id));
        v
    }

    // ---------- 任务 ----------

    pub fn create_task(
        &mut self,
        title: &str,
        flow_id: Option<Id>,
        now: DateTime<Utc>,
    ) -> Result<(Id, Feedback), CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::EmptyTitle);
        }
        let flow = self
            .flow(flow_id.ok_or(CoreError::NoFlowSelected)?)
            .ok_or(CoreError::FlowNotFound)?
            .clone();
        let first = flow.steps.first().ok_or(CoreError::NoSteps)?.clone();
        let task = Task {
            id: Uuid::new_v4(),
            title: title.to_string(),
            flow_id: Some(flow.id),
            flow_name: flow.name.clone(),
            steps: flow.steps.clone(),
            step_index: 0,
            due_at: now + Duration::minutes(first.minutes as i64),
            created_at: now,
            completed_at: None,
        };
        let id = task.id;
        let fb = Feedback::new(
            format!("已添加「{}」", task.title),
            format!(
                "{} · 第 1 步：{}（给 {}）",
                flow.name,
                first.name,
                fmt::duration(first.minutes)
            ),
        );
        self.tasks.push(task);
        Ok((id, fb))
    }

    /// 一键流转：非末步进入下一步并重新计时；末步归档。
    pub fn advance_task<Tz: TimeZone>(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        tz: &Tz,
    ) -> Result<Feedback, CoreError> {
        let t = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(CoreError::TaskNotFound)?;
        if t.is_done() {
            return Err(CoreError::TaskAlreadyDone);
        }
        let done_name = t.current_step().name.clone();
        let last = t.is_last_step();
        let entry = DoneEntry {
            id: Uuid::new_v4(),
            at: now,
            kind: if last { DoneKind::Task } else { DoneKind::Step },
            ref_id: t.id,
            title: t.title.clone(),
            detail: format!("{} · {}", t.flow_name, done_name),
        };
        self.done.push(entry);
        if last {
            t.completed_at = Some(now);
            return Ok(Feedback::new(
                format!("已完成「{}」，整个流程走完", done_name),
                format!("「{}」已移入 全部 → 已完成", t.title),
            ));
        }
        t.step_index += 1;
        let step = t.current_step().clone();
        t.due_at = now + Duration::minutes(step.minutes as i64);
        Ok(Feedback::new(
            format!("已完成「{}」→ 下一步：{}", done_name, step.name),
            format!(
                "{} · 给 {}，{} 到期",
                t.title,
                fmt::duration(step.minutes),
                fmt::due_label(t.due_at, now, tz)
            ),
        ))
    }

    /// 改期：只改当前任务 due，不改流程默认时长。
    pub fn postpone_task<Tz: TimeZone>(
        &mut self,
        id: Id,
        kind: Postpone,
        now: DateTime<Utc>,
        tz: &Tz,
    ) -> Result<Feedback, CoreError> {
        let t = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(CoreError::TaskNotFound)?;
        if t.is_done() {
            return Err(CoreError::TaskAlreadyDone);
        }
        t.due_at = match kind {
            Postpone::OneHour => t.due_at.max(now) + Duration::hours(1),
            Postpone::TomorrowTen => tomorrow_at(now, 10, tz),
            Postpone::Restart => now + Duration::minutes(t.current_step().minutes as i64),
        };
        let what = match kind {
            Postpone::OneHour => "已延后 1 小时",
            Postpone::TomorrowTen => "已改到明天 10:00",
            Postpone::Restart => "已按当前步骤重新计时",
        };
        Ok(Feedback::new(
            format!("{}：{}", what, t.title),
            format!("新的到期时间 {}", fmt::due_label(t.due_at, now, tz)),
        ))
    }

    /// 从「已完成」恢复：当前步骤为最后一步，due = now + 最后一步时长。
    pub fn restore_task<Tz: TimeZone>(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        tz: &Tz,
    ) -> Result<Feedback, CoreError> {
        let t = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(CoreError::TaskNotFound)?;
        if !t.is_done() {
            return Err(CoreError::TaskNotDone);
        }
        let task_id = t.id;
        t.completed_at = None;
        t.step_index = t.steps.len().saturating_sub(1);
        let step = t.current_step().clone();
        t.due_at = now + Duration::minutes(step.minutes as i64);
        let fb = Feedback::new(
            format!("已恢复「{}」", t.title),
            format!(
                "回到最后一步「{}」，{} 到期",
                step.name,
                fmt::due_label(t.due_at, now, tz)
            ),
        );
        // 任务回到进行中，「走完」的那条记录不再成立。
        self.done
            .retain(|e| !(e.kind == DoneKind::Task && e.ref_id == task_id));
        Ok(fb)
    }

    pub fn delete_task(&mut self, id: Id) -> Result<Feedback, CoreError> {
        let pos = self
            .tasks
            .iter()
            .position(|t| t.id == id)
            .ok_or(CoreError::TaskNotFound)?;
        let t = self.tasks.remove(pos);
        Ok(Feedback::new(
            format!("已删除「{}」", t.title),
            "可在 5 秒内撤销",
        ))
    }

    // ---------- 流程 ----------

    /// 新建或更新流程。只影响之后新建的任务。
    pub fn save_flow(
        &mut self,
        draft: &FlowDraft,
        now: DateTime<Utc>,
    ) -> Result<Feedback, CoreError> {
        draft.validate()?;
        let name = draft.name.trim().to_string();
        let steps: Vec<Step> = draft
            .steps
            .iter()
            .map(|s| Step::new(s.name.trim(), s.minutes))
            .collect();
        let count = steps.len();
        match draft
            .id
            .and_then(|id| self.flows.iter_mut().find(|f| f.id == id))
        {
            Some(f) => {
                f.name = name.clone();
                f.steps = steps;
                Ok(Feedback::new(
                    format!("已保存流程「{}」", name),
                    format!("共 {} 步，只影响之后新建的任务", count),
                ))
            }
            None => {
                self.flows.push(Flow {
                    id: draft.id.unwrap_or_else(Uuid::new_v4),
                    name: name.clone(),
                    steps,
                    created_at: now,
                });
                Ok(Feedback::new(
                    format!("已创建流程「{}」", name),
                    format!("共 {} 步，现在可以用它新建任务", count),
                ))
            }
        }
    }

    /// 删除流程；已创建的任务带着自己的步骤快照，不受影响。
    pub fn delete_flow(&mut self, id: Id) -> Result<Feedback, CoreError> {
        let pos = self
            .flows
            .iter()
            .position(|f| f.id == id)
            .ok_or(CoreError::FlowNotFound)?;
        let f = self.flows.remove(pos);
        Ok(Feedback::new(
            format!("已删除流程「{}」", f.name),
            "进行中的任务不受影响",
        ))
    }

    // ---------- 提醒 ----------

    pub fn add_reminder<Tz: TimeZone>(
        &mut self,
        title: &str,
        time: NaiveTime,
        repeat: Repeat,
        now: DateTime<Utc>,
        tz: &Tz,
    ) -> Result<(Id, Feedback), CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::EmptyTitle);
        }
        let next_due = next_reminder_time(time, repeat, now, tz);
        let r = Reminder {
            id: Uuid::new_v4(),
            title: title.to_string(),
            time,
            repeat,
            next_due,
            done_at: None,
            notified_due: None,
            snooze_until: None,
            created_at: now,
        };
        let id = r.id;
        let fb = Feedback::new(
            format!("已添加提醒「{}」", r.title),
            format!(
                "{} · 下次提醒 {}",
                repeat.short(),
                fmt::due_label(next_due, now, tz)
            ),
        );
        self.reminders.push(r);
        Ok((id, fb))
    }

    /// 添加指定日期的单次提醒。时间不晚于现在时返回 `TimeInPast`（不会悄悄顺延到明天）。
    pub fn add_reminder_on<Tz: TimeZone>(
        &mut self,
        title: &str,
        date: NaiveDate,
        time: NaiveTime,
        now: DateTime<Utc>,
        tz: &Tz,
    ) -> Result<(Id, Feedback), CoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(CoreError::EmptyTitle);
        }
        let due = at_local(date, time, tz);
        if due <= now {
            return Err(CoreError::TimeInPast);
        }
        let r = Reminder {
            id: Uuid::new_v4(),
            title: title.to_string(),
            time,
            repeat: Repeat::Once,
            next_due: due,
            done_at: None,
            notified_due: None,
            snooze_until: None,
            created_at: now,
        };
        let id = r.id;
        let fb = Feedback::new(
            format!("已添加提醒「{}」", r.title),
            format!("单次 · 提醒时间 {}", fmt::due_label(due, now, tz)),
        );
        self.reminders.push(r);
        Ok((id, fb))
    }

    /// 完成本次提醒：单次标记完成；重复提醒排到下一个 occurrence。
    pub fn complete_reminder<Tz: TimeZone>(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        tz: &Tz,
    ) -> Result<Feedback, CoreError> {
        let r = self
            .reminders
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or(CoreError::ReminderNotFound)?;
        r.snooze_until = None;
        self.done.push(DoneEntry {
            id: Uuid::new_v4(),
            at: now,
            kind: DoneKind::Reminder,
            ref_id: r.id,
            title: r.title.clone(),
            detail: r.repeat.short().to_string(),
        });
        match r.repeat {
            Repeat::Once => {
                r.done_at = Some(now);
                Ok(Feedback::new(
                    format!("已完成提醒「{}」", r.title),
                    "单次提醒已处理",
                ))
            }
            Repeat::Daily | Repeat::Weekdays => {
                let base = r.next_due.max(now);
                r.next_due = next_occurrence_after(r.time, r.repeat, base, tz);
                Ok(Feedback::new(
                    format!("已完成提醒「{}」", r.title),
                    format!("下次提醒：{}", fmt::due_label(r.next_due, now, tz)),
                ))
            }
        }
    }

    pub fn snooze_reminder(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        minutes: i64,
    ) -> Result<(), CoreError> {
        let r = self
            .reminders
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or(CoreError::ReminderNotFound)?;
        r.snooze_until = Some(now + Duration::minutes(minutes));
        Ok(())
    }

    pub fn delete_reminder(&mut self, id: Id) -> Result<Feedback, CoreError> {
        let pos = self
            .reminders
            .iter()
            .position(|r| r.id == id)
            .ok_or(CoreError::ReminderNotFound)?;
        let r = self.reminders.remove(pos);
        Ok(Feedback::new(
            format!("已删除提醒「{}」", r.title),
            "可在 5 秒内撤销",
        ))
    }

    /// 需要现在通知的提醒（到点未通知，或稍后提醒已到）。
    pub fn due_reminders(&self, now: DateTime<Utc>) -> Vec<Id> {
        self.reminders
            .iter()
            .filter(|r| r.is_due(now))
            .map(|r| r.id)
            .collect()
    }

    /// 标记已通知，防止同一 occurrence 重复弹出。
    pub fn mark_fired(&mut self, ids: &[Id]) {
        for r in self.reminders.iter_mut().filter(|r| ids.contains(&r.id)) {
            r.snooze_until = None;
            r.notified_due = Some(r.next_due);
        }
    }

    /// 重复提醒若停在今天之前的 occurrence（应用关闭/跨天），
    /// 合并到今天的第一个 occurrence，避免历史积压。返回是否有变更。
    pub fn catch_up_reminders<Tz: TimeZone>(&mut self, now: DateTime<Utc>, tz: &Tz) -> bool {
        let today_start = start_of_day(local_date(now, tz), tz);
        let mut changed = false;
        for r in self.reminders.iter_mut() {
            if r.repeat == Repeat::Once || r.done_at.is_some() || r.next_due >= today_start {
                continue;
            }
            // 仍有未通知的历史 occurrence 时先不要推进，等通知发出后再合并。
            if r.is_due(now) {
                continue;
            }
            r.next_due =
                next_occurrence_after(r.time, r.repeat, today_start - Duration::seconds(1), tz);
            r.snooze_until = None;
            changed = true;
        }
        changed
    }
}

impl Reminder {
    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        if self.done_at.is_some() {
            return false;
        }
        if let Some(s) = self.snooze_until {
            return s <= now;
        }
        self.next_due <= now && self.notified_due != Some(self.next_due)
    }
}

/// 添加提醒时的下次时间：今日时间已过则顺延（单次 → 明天；重复按规则）。
pub fn next_reminder_time<Tz: TimeZone>(
    time: NaiveTime,
    repeat: Repeat,
    now: DateTime<Utc>,
    tz: &Tz,
) -> DateTime<Utc> {
    next_occurrence_after(time, repeat, now, tz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::at_local;
    use chrono::{FixedOffset, NaiveDate};

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(8 * 3600).unwrap()
    }
    fn local(d: u32, h: u32, m: u32) -> DateTime<Utc> {
        at_local(
            NaiveDate::from_ymd_opt(2025, 10, d).unwrap(),
            NaiveTime::from_hms_opt(h, m, 0).unwrap(),
            &tz(),
        )
    }
    fn flow3() -> FlowDraft {
        FlowDraft {
            id: None,
            name: "年度续约".into(),
            steps: vec![
                Step::new("首次联系", 1440),
                Step::new("确认方案需求", 240),
                Step::new("安排签约", 120),
            ],
        }
    }
    fn setup() -> (Data, Id, DateTime<Utc>) {
        let now = local(24, 10, 45);
        let mut d = Data::default();
        d.save_flow(&flow3(), now).unwrap();
        let fid = d.flows[0].id;
        (d, fid, now)
    }

    #[test]
    fn done_log_records_steps_task_and_restore_removes_task_entry() {
        let (mut d, fid, now) = setup();
        let (id, _) = d.create_task("华东制造", Some(fid), now).unwrap();
        d.advance_task(id, now, &tz()).unwrap();
        d.advance_task(id, now + Duration::hours(1), &tz()).unwrap();
        d.advance_task(id, now + Duration::hours(2), &tz()).unwrap();
        let kinds: Vec<DoneKind> = d.done.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [DoneKind::Step, DoneKind::Step, DoneKind::Task]);
        assert_eq!(d.done[0].detail, "年度续约 · 首次联系");
        assert!(d
            .done
            .iter()
            .all(|e| e.ref_id == id && e.title == "华东制造"));
        d.restore_task(id, now + Duration::hours(3), &tz()).unwrap();
        let kinds: Vec<DoneKind> = d.done.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [DoneKind::Step, DoneKind::Step]);
    }

    #[test]
    fn done_log_survives_task_delete_and_records_reminders() {
        let (mut d, fid, now) = setup();
        let (id, _) = d.create_task("A", Some(fid), now).unwrap();
        d.advance_task(id, now, &tz()).unwrap();
        d.delete_task(id).unwrap();
        let t = NaiveTime::from_hms_opt(17, 30, 0).unwrap();
        let (rid, _) = d
            .add_reminder("日报", t, Repeat::Weekdays, now, &tz())
            .unwrap();
        d.complete_reminder(rid, now, &tz()).unwrap();
        assert_eq!(d.done.len(), 2);
        assert_eq!(d.done[1].kind, DoneKind::Reminder);
        assert_eq!(d.done[1].detail, "每个工作日");
    }

    #[test]
    fn done_by_day_groups_newest_first_and_filters() {
        let (mut d, fid, _) = setup();
        let (id, _) = d.create_task("A", Some(fid), local(20, 9, 0)).unwrap();
        d.advance_task(id, local(20, 9, 30), &tz()).unwrap();
        d.advance_task(id, local(22, 8, 0), &tz()).unwrap();
        d.advance_task(id, local(22, 18, 0), &tz()).unwrap();
        let days = d.done_by_day(&tz(), None);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].0, NaiveDate::from_ymd_opt(2025, 10, 22).unwrap());
        assert_eq!(days[0].1.len(), 2);
        assert!(days[0].1[0].at > days[0].1[1].at);
        let since = NaiveDate::from_ymd_opt(2025, 10, 21).unwrap();
        assert_eq!(d.done_by_day(&tz(), Some(since)).len(), 1);
    }

    #[test]
    fn add_reminder_on_today_works_and_past_is_rejected() {
        let (mut d, _, now) = setup(); // 10-24 10:45
        let today = NaiveDate::from_ymd_opt(2025, 10, 24).unwrap();
        let later = NaiveTime::from_hms_opt(11, 0, 0).unwrap();
        let (id, _) = d
            .add_reminder_on("给李总回电话", today, later, now, &tz())
            .unwrap();
        let r = d.reminders.iter().find(|r| r.id == id).unwrap();
        assert_eq!(r.next_due, local(24, 11, 0));
        assert_eq!(d.today_reminders(now, &tz()).len(), 1);
        let past = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        assert_eq!(
            d.add_reminder_on("x", today, past, now, &tz()).unwrap_err(),
            CoreError::TimeInPast
        );
        let tomorrow = today.succ_opt().unwrap();
        assert!(d.add_reminder_on("x", tomorrow, past, now, &tz()).is_ok());
    }

    #[test]
    fn new_task_starts_at_first_step() {
        let (mut d, fid, now) = setup();
        let (id, _) = d.create_task("  华东制造  ", Some(fid), now).unwrap();
        let t = d.tasks.iter().find(|t| t.id == id).unwrap();
        assert_eq!(t.title, "华东制造");
        assert_eq!(t.step_index, 0);
        assert_eq!(t.due_at, now + Duration::minutes(1440));
        assert_eq!(t.steps.len(), 3);
    }

    #[test]
    fn same_title_allowed_and_empty_rejected() {
        let (mut d, fid, now) = setup();
        d.create_task("A", Some(fid), now).unwrap();
        d.create_task("A", Some(fid), now).unwrap();
        assert_eq!(d.active_count(), 2);
        assert_eq!(
            d.create_task("  ", Some(fid), now).unwrap_err(),
            CoreError::EmptyTitle
        );
    }

    #[test]
    fn advance_walks_all_steps_then_archives() {
        let (mut d, fid, now) = setup();
        let (id, _) = d.create_task("A", Some(fid), now).unwrap();
        let t1 = now + Duration::minutes(5);
        let fb = d.advance_task(id, t1, &tz()).unwrap();
        assert!(fb.title.contains("首次联系") && fb.title.contains("确认方案需求"));
        let t = &d.tasks[0];
        assert_eq!(t.step_index, 1);
        assert_eq!(t.due_at, t1 + Duration::minutes(240));
        let t2 = t1 + Duration::minutes(1);
        d.advance_task(id, t2, &tz()).unwrap();
        assert_eq!(d.tasks[0].step_index, 2);
        let t3 = t2 + Duration::minutes(1);
        let fb = d.advance_task(id, t3, &tz()).unwrap();
        assert!(fb.detail.contains("已完成"));
        assert_eq!(d.tasks[0].completed_at, Some(t3));
        assert_eq!(d.active_count(), 0);
        assert_eq!(
            d.advance_task(id, t3, &tz()).unwrap_err(),
            CoreError::TaskAlreadyDone
        );
    }

    #[test]
    fn restore_goes_to_last_step() {
        let (mut d, fid, now) = setup();
        let (id, _) = d.create_task("A", Some(fid), now).unwrap();
        for _ in 0..3 {
            d.advance_task(id, now, &tz()).unwrap();
        }
        let later = now + Duration::hours(1);
        d.restore_task(id, later, &tz()).unwrap();
        let t = &d.tasks[0];
        assert!(t.completed_at.is_none());
        assert_eq!(t.step_index, 2);
        assert_eq!(t.due_at, later + Duration::minutes(120));
    }

    #[test]
    fn flow_edits_do_not_touch_existing_tasks() {
        let (mut d, fid, now) = setup();
        let (old, _) = d.create_task("旧", Some(fid), now).unwrap();
        let mut draft = FlowDraft::from_flow(d.flow(fid).unwrap());
        draft.steps.swap(0, 2);
        draft.steps[0].minutes = 30;
        d.save_flow(&draft, now).unwrap();
        let (new, _) = d.create_task("新", Some(fid), now).unwrap();
        let old_t = d.tasks.iter().find(|t| t.id == old).unwrap();
        let new_t = d.tasks.iter().find(|t| t.id == new).unwrap();
        assert_eq!(old_t.steps[0].name, "首次联系");
        assert_eq!(old_t.due_at, now + Duration::minutes(1440));
        assert_eq!(new_t.steps[0].name, "安排签约");
        assert_eq!(new_t.due_at, now + Duration::minutes(30));
        // 删除流程同样不影响任务
        d.delete_flow(fid).unwrap();
        assert_eq!(d.active_count(), 2);
        assert_eq!(d.tasks[0].flow_name, "年度续约");
    }

    #[test]
    fn flow_validation() {
        let mut d = Data::default();
        let now = Utc::now();
        let mut f = flow3();
        f.name = "  ".into();
        assert_eq!(d.save_flow(&f, now).unwrap_err(), CoreError::FlowNameEmpty);
        let mut f = flow3();
        f.steps.clear();
        assert_eq!(d.save_flow(&f, now).unwrap_err(), CoreError::NoSteps);
        let mut f = flow3();
        f.steps[1].name = " ".into();
        assert_eq!(
            d.save_flow(&f, now).unwrap_err(),
            CoreError::StepNameEmpty(2)
        );
        let mut f = flow3();
        f.steps[2].minutes = 0;
        assert_eq!(
            d.save_flow(&f, now).unwrap_err(),
            CoreError::StepDuration(3)
        );
        assert!(d.flows.is_empty());
    }

    #[test]
    fn sorting_overdue_first_and_priorities() {
        let (mut d, fid, now) = setup();
        d.create_task("远", Some(fid), now).unwrap();
        d.create_task("近", Some(fid), now - Duration::days(3))
            .unwrap();
        let v = d.active_tasks();
        assert_eq!(v[0].title, "近");
        assert!(v[0].is_overdue(now));
        assert_eq!(d.overdue_count(now), 1);
    }

    #[test]
    fn postpone_variants() {
        let (mut d, fid, now) = setup();
        let (id, _) = d
            .create_task("A", Some(fid), now - Duration::days(2))
            .unwrap();
        // due 已过期：延后 1 小时以 now 为基准
        d.postpone_task(id, Postpone::OneHour, now, &tz()).unwrap();
        assert_eq!(d.tasks[0].due_at, now + Duration::hours(1));
        // 未过期：以 due 为基准
        let due = d.tasks[0].due_at;
        d.postpone_task(id, Postpone::OneHour, now, &tz()).unwrap();
        assert_eq!(d.tasks[0].due_at, due + Duration::hours(1));
        d.postpone_task(id, Postpone::TomorrowTen, now, &tz())
            .unwrap();
        assert_eq!(d.tasks[0].due_at, local(25, 10, 0));
        d.postpone_task(id, Postpone::Restart, now, &tz()).unwrap();
        assert_eq!(d.tasks[0].due_at, now + Duration::minutes(1440));
        // 流程默认时长不变
        assert_eq!(d.flows[0].steps[0].minutes, 1440);
    }

    #[test]
    fn once_reminder_passed_goes_tomorrow_and_completes() {
        let (mut d, _, now) = setup();
        let t = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let (id, _) = d.add_reminder("早会", t, Repeat::Once, now, &tz()).unwrap();
        assert_eq!(d.reminders[0].next_due, local(25, 9, 0));
        assert!(d.today_reminders(now, &tz()).is_empty());
        let tomorrow = local(25, 9, 5);
        assert_eq!(d.today_reminders(tomorrow, &tz()).len(), 1);
        d.complete_reminder(id, tomorrow, &tz()).unwrap();
        assert!(d.today_reminders(tomorrow, &tz()).is_empty());
        assert!(d.reminders[0].done_at.is_some());
    }

    #[test]
    fn weekday_reminder_completion_reappears_next_occurrence() {
        let (mut d, _, now) = setup(); // 周五 10:45
        let t = NaiveTime::from_hms_opt(17, 30, 0).unwrap();
        let (id, _) = d
            .add_reminder("日报", t, Repeat::Weekdays, now, &tz())
            .unwrap();
        assert_eq!(d.reminders[0].next_due, local(24, 17, 30));
        assert_eq!(d.today_reminders(now, &tz()).len(), 1);
        let fb = d.complete_reminder(id, local(24, 17, 40), &tz()).unwrap();
        assert!(fb.detail.contains("10月27日 17:30"));
        assert!(d.today_reminders(local(24, 18, 0), &tz()).is_empty());
        assert_eq!(d.today_reminders(local(27, 9, 0), &tz()).len(), 1);
    }

    #[test]
    fn early_completion_skips_todays_occurrence() {
        let (mut d, _, now) = setup();
        let t = NaiveTime::from_hms_opt(17, 30, 0).unwrap();
        let (id, _) = d
            .add_reminder("日报", t, Repeat::Daily, now, &tz())
            .unwrap();
        d.complete_reminder(id, now, &tz()).unwrap();
        assert_eq!(d.reminders[0].next_due, local(25, 17, 30));
    }

    #[test]
    fn firing_is_deduplicated_and_snooze_works() {
        let (mut d, _, now) = setup();
        let t = NaiveTime::from_hms_opt(11, 30, 0).unwrap();
        let (id, _) = d
            .add_reminder("发合同", t, Repeat::Daily, now, &tz())
            .unwrap();
        assert!(d.due_reminders(local(24, 11, 29)).is_empty());
        let at = local(24, 11, 30);
        assert_eq!(d.due_reminders(at), vec![id]);
        d.mark_fired(&[id]);
        assert!(d.due_reminders(at + Duration::minutes(30)).is_empty());
        d.snooze_reminder(id, at, 10).unwrap();
        assert!(d.due_reminders(at + Duration::minutes(9)).is_empty());
        assert_eq!(d.due_reminders(at + Duration::minutes(10)), vec![id]);
        d.mark_fired(&[id]);
        assert!(d.due_reminders(at + Duration::minutes(11)).is_empty());
    }

    #[test]
    fn missed_reminders_merge_then_catch_up() {
        let (mut d, _, now) = setup();
        let t = NaiveTime::from_hms_opt(17, 30, 0).unwrap();
        d.add_reminder("日报", t, Repeat::Daily, now, &tz())
            .unwrap();
        // 应用关闭了三天，周一早上重新启动
        let later = local(27, 8, 0);
        let due = d.due_reminders(later);
        assert_eq!(due.len(), 1); // 只补发一次
        d.mark_fired(&due);
        assert!(d.catch_up_reminders(later, &tz()));
        assert_eq!(d.reminders[0].next_due, local(27, 17, 30));
        assert!(d.due_reminders(later).is_empty());
        // 到点后会正常再触发
        assert_eq!(d.due_reminders(local(27, 17, 30)).len(), 1);
    }

    #[test]
    fn delete_task_and_reminder() {
        let (mut d, fid, now) = setup();
        let (id, _) = d.create_task("A", Some(fid), now).unwrap();
        d.delete_task(id).unwrap();
        assert!(d.tasks.is_empty());
        assert_eq!(d.delete_task(id).unwrap_err(), CoreError::TaskNotFound);
    }
}
