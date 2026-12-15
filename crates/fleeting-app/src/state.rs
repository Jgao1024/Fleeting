//! 单一事实来源：业务数据、设置、撤销栈、toast、提醒调度。
//! 主窗口、桌面卡片、托盘卡片与全局 toast 只渲染这份状态；任何入口的操作都在这里
//! 立即事务写库，然后由 UI 层请求所有窗口重绘。

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDate, NaiveTime, Utc};
use fleeting_core::brief::local_hour;
use fleeting_core::schedule::local_date;
use fleeting_core::{
    Brief, CoreError, Data, DayPhase, Feedback, FlowDraft, Id, Postpone, Repeat, Settings,
};
use fleeting_store::Store;

use crate::events::{Bus, UiEvent};
use crate::platform::{self, NoteKind};

pub const UNDO_SECS: f32 = 6.0;
pub const UNDO_FLOW_SECS: f32 = 5.5;
const INFO_SECS: f32 = 3.5;
const SNOOZE_MINUTES: i64 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct ToastMsg {
    pub id: u64,
    pub title: String,
    pub detail: String,
    pub created: Instant,
    pub ttl: Duration,
    pub undoable: bool,
    pub kind: ToastKind,
}

impl ToastMsg {
    pub fn remaining(&self) -> f32 {
        (self.ttl.as_secs_f32() - self.created.elapsed().as_secs_f32()).max(0.0)
    }
}

struct Undo {
    snapshot: Data,
    deadline: Instant,
}

pub struct BriefBanner {
    pub date: NaiveDate,
    pub dismissed: bool,
}

pub struct AppState {
    pub data: Data,
    pub settings: Settings,
    store: Store,
    undo: Option<Undo>,
    pub toast: Option<ToastMsg>,
    pub brief: Option<BriefBanner>,
    /// 数据库错误提示（可见，不静默丢数据）。
    pub db_error: Option<String>,
    pub bus: Bus,
    next_toast_id: u64,
    /// 刚被流转/改期的任务，用于卡片描边脉冲动效。
    pub pulse: HashMap<Id, Instant>,
    brief_snooze_until: Option<Instant>,
    last_settings_save: Instant,
    settings_dirty: bool,
}

pub fn now() -> DateTime<Utc> {
    Utc::now()
}

impl AppState {
    pub fn new(store: Store, bus: Bus, startup_error: Option<String>) -> Result<Self, String> {
        let data = store.load().map_err(|e| e.to_string())?;
        let settings = store.load_settings().map_err(|e| e.to_string())?;
        Ok(Self {
            data,
            settings,
            store,
            undo: None,
            toast: None,
            brief: None,
            db_error: startup_error,
            bus,
            next_toast_id: 1,
            pulse: HashMap::new(),
            brief_snooze_until: None,
            last_settings_save: Instant::now(),
            settings_dirty: false,
        })
    }

    pub fn tz(&self) -> Local {
        Local
    }

    pub fn phase(&self) -> DayPhase {
        self.settings.theme.resolve(local_hour(now(), &Local))
    }

    pub fn today(&self) -> NaiveDate {
        local_date(now(), &Local)
    }

    // ---------- 持久化 ----------

    fn persist(&mut self, old: &Data) -> bool {
        match self.store.save_changes(old, &self.data) {
            Ok(()) => {
                self.db_error = None;
                true
            }
            Err(e) => {
                tracing::error!("写入数据库失败：{e}");
                self.db_error = Some(format!("保存失败：{e}"));
                false
            }
        }
    }

    pub fn save_settings(&mut self) {
        match self.store.save_settings(&self.settings) {
            Ok(()) => {
                self.settings_dirty = false;
                self.last_settings_save = Instant::now();
            }
            Err(e) => {
                tracing::error!("保存设置失败：{e}");
                self.db_error = Some(format!("保存设置失败：{e}"));
            }
        }
    }

    /// 窗口位置等高频变化的设置：标记脏，由 `tick_ui` 节流写入。
    pub fn mark_settings_dirty(&mut self) {
        self.settings_dirty = true;
    }

    // ---------- toast / 撤销 ----------

    fn show_toast(&mut self, fb: &Feedback, ttl: f32, undoable: bool, kind: ToastKind) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toast = Some(ToastMsg {
            id,
            title: fb.title.clone(),
            detail: fb.detail.clone(),
            created: Instant::now(),
            ttl: Duration::from_secs_f32(ttl),
            undoable,
            kind,
        });
        self.bus.send(UiEvent::Tick);
    }

    pub fn error_toast(&mut self, msg: impl Into<String>) {
        let fb = Feedback {
            title: msg.into(),
            detail: String::new(),
        };
        self.show_toast(&fb, 4.5, false, ToastKind::Error);
    }

    pub fn info_toast(&mut self, title: impl Into<String>, detail: impl Into<String>) {
        let fb = Feedback {
            title: title.into(),
            detail: detail.into(),
        };
        self.show_toast(&fb, INFO_SECS, false, ToastKind::Info);
    }

    /// 执行一个会改变数据的动作：先快照，成功则事务写库并登记撤销；失败则原样回滚。
    pub fn run<F>(&mut self, undo_secs: f32, f: F) -> Result<Feedback, CoreError>
    where
        F: FnOnce(&mut Data, DateTime<Utc>, &Local) -> Result<Feedback, CoreError>,
    {
        let snapshot = self.data.clone();
        match f(&mut self.data, now(), &Local) {
            Ok(fb) => {
                if !self.persist(&snapshot) {
                    self.data = snapshot;
                    return Err(CoreError::Other("保存失败，操作已取消".into()));
                }
                self.undo = Some(Undo {
                    snapshot,
                    deadline: Instant::now() + Duration::from_secs_f32(undo_secs),
                });
                self.show_toast(&fb, undo_secs, true, ToastKind::Info);
                Ok(fb)
            }
            Err(e) => {
                self.data = snapshot;
                Err(e)
            }
        }
    }

    /// 与 `run` 相同，但把校验错误直接作为 toast 展示（卡片/托盘里没有表单）。
    fn run_toast<F>(&mut self, undo_secs: f32, f: F)
    where
        F: FnOnce(&mut Data, DateTime<Utc>, &Local) -> Result<Feedback, CoreError>,
    {
        if let Err(e) = self.run(undo_secs, f) {
            self.error_toast(e.to_string());
        }
    }

    pub fn can_undo(&self) -> bool {
        self.undo
            .as_ref()
            .is_some_and(|u| Instant::now() < u.deadline)
    }

    pub fn undo(&mut self) {
        let Some(u) = self.undo.take() else { return };
        if Instant::now() >= u.deadline {
            return;
        }
        let current = self.data.clone();
        self.data = u.snapshot;
        if !self.persist(&current) {
            self.data = current;
            self.error_toast("撤销失败：无法写入数据库");
            return;
        }
        self.info_toast("已撤销", "已恢复到操作之前的状态");
    }

    // ---------- 业务动作 ----------

    fn pulse_for(&mut self, id: Id) {
        self.pulse.insert(id, Instant::now());
    }

    pub fn advance(&mut self, id: Id) {
        self.run_toast(UNDO_SECS, |d, now, tz| d.advance_task(id, now, tz));
        self.pulse_for(id);
    }

    pub fn postpone(&mut self, id: Id, kind: Postpone) {
        self.run_toast(UNDO_SECS, |d, now, tz| d.postpone_task(id, kind, now, tz));
        self.pulse_for(id);
    }

    pub fn restore(&mut self, id: Id) {
        self.run_toast(UNDO_SECS, |d, now, tz| d.restore_task(id, now, tz));
        self.pulse_for(id);
    }

    pub fn delete_task(&mut self, id: Id) {
        self.run_toast(UNDO_SECS, |d, _, _| d.delete_task(id));
    }

    pub fn create_task(&mut self, title: &str, flow: Option<Id>) -> Result<(), CoreError> {
        let title = title.to_string();
        let mut new_id = None;
        self.run(UNDO_SECS, |d, now, _| {
            let (id, fb) = d.create_task(&title, flow, now)?;
            new_id = Some(id);
            Ok(fb)
        })?;
        if let Some(id) = new_id {
            self.pulse_for(id);
        }
        Ok(())
    }

    pub fn save_flow(&mut self, draft: &FlowDraft) -> Result<(), CoreError> {
        let draft = draft.clone();
        self.run(UNDO_FLOW_SECS, |d, now, _| d.save_flow(&draft, now))
            .map(|_| ())
    }

    pub fn delete_flow(&mut self, id: Id) {
        self.run_toast(UNDO_FLOW_SECS, |d, _, _| d.delete_flow(id));
    }

    pub fn add_reminder(
        &mut self,
        title: &str,
        time: NaiveTime,
        repeat: Repeat,
    ) -> Result<(), CoreError> {
        let title = title.to_string();
        self.run(UNDO_SECS, |d, now, tz| {
            d.add_reminder(&title, time, repeat, now, tz)
                .map(|(_, fb)| fb)
        })
        .map(|_| ())
    }

    /// 添加指定日期的单次提醒。
    pub fn add_reminder_on(
        &mut self,
        title: &str,
        date: NaiveDate,
        time: NaiveTime,
    ) -> Result<(), CoreError> {
        let title = title.to_string();
        self.run(UNDO_SECS, |d, now, tz| {
            d.add_reminder_on(&title, date, time, now, tz)
                .map(|(_, fb)| fb)
        })
        .map(|_| ())
    }

    pub fn complete_reminder(&mut self, id: Id) {
        self.run_toast(UNDO_SECS, |d, now, tz| d.complete_reminder(id, now, tz));
    }

    pub fn delete_reminder(&mut self, id: Id) {
        self.run_toast(UNDO_SECS, |d, _, _| d.delete_reminder(id));
    }

    /// 开发/截图辅助（`--seed-demo`）：仅在数据库为空时灌入设计稿里的演示数据。
    pub fn seed_demo(&mut self) {
        if !self.data.flows.is_empty() || !self.data.tasks.is_empty() {
            return;
        }
        use fleeting_core::Step;
        let n = now();
        let old = self.data.clone();
        let mk = |name: &str, steps: &[(&str, u32)]| FlowDraft {
            id: None,
            name: name.into(),
            steps: steps.iter().map(|(a, b)| Step::new(*a, *b)).collect(),
        };
        let d = &mut self.data;
        let _ = d.save_flow(
            &mk(
                "年度续约流程",
                &[
                    ("首次联系", 1440),
                    ("确认方案需求", 240),
                    ("提交报价审批", 1440),
                    ("安排签约", 120),
                ],
            ),
            n,
        );
        let _ = d.save_flow(
            &mk(
                "新客开发流程",
                &[
                    ("找到关键联系人", 1440),
                    ("首次沟通", 1440),
                    ("确认需求", 2880),
                    ("提交报价", 1440),
                    ("安排成交", 1440),
                ],
            ),
            n,
        );
        let _ = d.save_flow(
            &mk(
                "回款跟进流程",
                &[("开具发票", 1440), ("寄送发票", 2880), ("确认到账", 4320)],
            ),
            n,
        );
        let (f1, f2, f3) = (d.flows[0].id, d.flows[1].id, d.flows[2].id);
        if let Ok((id, _)) = d.create_task(
            "华东制造 · 年度续约",
            Some(f1),
            n - chrono::Duration::minutes(1440 + 240 + 135),
        ) {
            let _ = d.advance_task(id, n - chrono::Duration::minutes(240 + 135), &Local);
        }
        if let Ok((id, _)) = d.create_task(
            "恒远物流 · 车队管理系统",
            Some(f2),
            n - chrono::Duration::minutes(3000),
        ) {
            let _ = d.advance_task(id, n - chrono::Duration::minutes(1500), &Local);
            let _ = d.advance_task(id, n - chrono::Duration::minutes(60), &Local);
            let _ = d.postpone_task(id, Postpone::Restart, n, &Local);
        }
        if let Ok((id, _)) = d.create_task("北辰医疗 · 设备维保续签", Some(f3), n) {
            let _ = d.advance_task(id, n, &Local);
            let _ = d.advance_task(id, n, &Local);
        }
        let _ = d.add_reminder(
            "给李总发合同扫描件",
            NaiveTime::from_hms_opt(11, 30, 0).unwrap_or_default(),
            Repeat::Once,
            n,
            &Local,
        );
        let _ = d.add_reminder(
            "写今日销售日报",
            NaiveTime::from_hms_opt(17, 30, 0).unwrap_or_default(),
            Repeat::Weekdays,
            n,
            &Local,
        );
        self.persist(&old);
    }

    // ---------- 设置 ----------

    /// 应用设置修改：写库，并让开机自启等系统设置真实生效。
    pub fn apply_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.settings, new);
        if old.autostart != self.settings.autostart {
            if let Err(e) = platform::set_autostart(self.settings.autostart) {
                tracing::error!("开机自启设置失败：{e}");
                self.settings.autostart = old.autostart;
                self.error_toast(e);
            }
        }
        self.save_settings();
    }

    // ---------- 简报 ----------

    pub fn brief_now(&self) -> Brief {
        Brief::compute(&self.data, now(), &Local)
    }

    /// 每个本地自然日第一次启动/打开时生成一次简报。
    pub fn ensure_morning_brief(&mut self) {
        if !self.settings.morning_brief {
            return;
        }
        let today = self.today();
        if self.settings.last_brief_date == Some(today) {
            return;
        }
        self.settings.last_brief_date = Some(today);
        self.save_settings();
        self.brief = Some(BriefBanner {
            date: today,
            dismissed: false,
        });
        self.notify_brief();
    }

    fn notify_brief(&mut self) {
        let b = self.brief_now();
        if b.is_empty() || !self.settings.notifications {
            return;
        }
        if let Err(e) = platform::notify(
            &NoteKind::Brief,
            &format!("{} · 晨间简报", platform::APP_NAME),
            &format!("{}\n{}", b.headline(), b.body()),
            &self.bus,
        ) {
            tracing::warn!("简报通知失败：{e}");
        }
    }

    pub fn brief_visible(&self) -> bool {
        self.settings.morning_brief
            && self
                .brief
                .as_ref()
                .is_some_and(|b| !b.dismissed && b.date == self.today())
    }

    pub fn dismiss_brief(&mut self) {
        if let Some(b) = self.brief.as_mut() {
            b.dismissed = true;
        }
    }

    pub fn snooze_brief(&mut self) {
        self.brief_snooze_until =
            Some(Instant::now() + Duration::from_secs(SNOOZE_MINUTES as u64 * 60));
    }

    // ---------- 调度（由调度线程的 Tick 驱动） ----------

    pub fn snooze_reminders(&mut self, ids: &[Id]) {
        let old = self.data.clone();
        let t = now();
        for id in ids {
            let _ = self.data.snooze_reminder(*id, t, SNOOZE_MINUTES);
        }
        if let Some(u) = self.undo.as_mut() {
            for id in ids {
                let _ = u.snapshot.snooze_reminder(*id, t, SNOOZE_MINUTES);
            }
        }
        self.persist(&old);
        self.info_toast("稍后提醒", format!("{} 分钟后再次提醒你", SNOOZE_MINUTES));
    }

    /// 触发到点提醒（合并为一条通知）、合并历史积压、清理过期的 toast 与撤销。
    pub fn tick(&mut self) {
        let t = now();
        if self
            .undo
            .as_ref()
            .is_some_and(|u| Instant::now() >= u.deadline)
        {
            self.undo = None;
        }
        if self.toast.as_ref().is_some_and(|m| m.remaining() <= 0.0) {
            self.toast = None;
        }
        self.pulse
            .retain(|_, at| at.elapsed() < Duration::from_millis(1200));

        let due = self.data.due_reminders(t);
        let old = self.data.clone();
        let mut changed = false;
        if !due.is_empty() {
            let items: Vec<_> = self
                .data
                .reminders
                .iter()
                .filter(|r| due.contains(&r.id))
                .map(|r| (r.title.clone(), r.time))
                .collect();
            let (title, body) = if items.len() == 1 {
                (
                    format!("提醒：{}", items[0].0),
                    format!("{} 到点了", items[0].1.format("%H:%M")),
                )
            } else {
                (
                    format!("{} 条提醒到点了", items.len()),
                    items
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join("、"),
                )
            };
            if self.settings.notifications {
                match platform::notify(&NoteKind::Reminders(due.clone()), &title, &body, &self.bus)
                {
                    Ok(()) => tracing::info!("已发出提醒通知：{title}"),
                    Err(e) => tracing::warn!("提醒通知失败：{e}"),
                }
            } else {
                tracing::info!("通知已关闭，跳过提醒通知：{title}");
            }
            self.data.mark_fired(&due);
            if let Some(u) = self.undo.as_mut() {
                u.snapshot.mark_fired(&due);
            }
            changed = true;
        }
        if self.data.catch_up_reminders(t, &Local) {
            changed = true;
        }
        if changed {
            self.persist(&old);
        }

        if self
            .brief_snooze_until
            .is_some_and(|at| Instant::now() >= at)
        {
            self.brief_snooze_until = None;
            self.notify_brief();
        }
        // 跨天后允许重新生成简报（应用常驻多日的场景）。
        if self.brief.is_none() || self.brief.as_ref().is_some_and(|b| b.date != self.today()) {
            self.ensure_morning_brief();
        }
    }

    /// 每帧调用：节流写入窗口位置等设置。
    pub fn tick_ui(&mut self) {
        if self.settings_dirty && self.last_settings_save.elapsed() > Duration::from_millis(800) {
            self.save_settings();
        }
    }
}
