//! 单一事实来源：业务数据、设置、撤销栈、toast、提醒调度与平台能力调用。
//! 所有入口（主窗口、桌面卡片、托盘卡片、通知）的操作都在这里立即事务写库，
//! 然后由命令桥把新的 [`Snapshot`](crate::Snapshot) 广播给所有窗口。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDate, NaiveTime, Utc};
use fleeting_core::brief::local_hour;
use fleeting_core::schedule::local_date;
use fleeting_core::{
    Brief, CoreError, Data, DayPhase, Feedback, FlowDraft, Id, Postpone, Repeat, Settings, Step,
    ThemeMode, WinGeom,
};
use fleeting_platform::{NoteKind, Platform};
use fleeting_store::Store;

use crate::types::{CardPositionView, SettingsInput, SettingsView, WindowGeometryView};
use crate::view::{build_snapshot, ReviewRange, Snapshot};

pub const UNDO_SECS: f32 = 6.0;
pub const UNDO_FLOW_SECS: f32 = 5.5;
const INFO_SECS: f32 = 3.5;
const SNOOZE_MINUTES: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub fn remaining_ms(&self) -> i64 {
        ((self.ttl.as_secs_f64() - self.created.elapsed().as_secs_f64()).max(0.0) * 1000.0) as i64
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

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("{0}")]
    Message(String),
    #[error("找不到对应的事项")]
    NotFound,
}

pub struct AppState {
    pub data: Data,
    pub settings: Settings,
    store: Store,
    pub platform: Arc<dyn Platform>,
    pub data_dir: PathBuf,
    undo: Option<Undo>,
    pub toast: Option<ToastMsg>,
    pub brief: Option<BriefBanner>,
    /// 数据库错误提示（可见，不静默丢数据）。
    pub db_error: Option<String>,
    next_toast_id: u64,
    /// 刚被流转/改期的任务，用于卡片描边脉冲动效。
    pub pulse: HashMap<Id, Instant>,
    brief_snooze_until: Option<Instant>,
    last_settings_save: Instant,
    settings_dirty: bool,
    /// 回顾页所选范围（仅界面状态，不写库）。
    pub review_range: ReviewRange,
}

pub fn now() -> DateTime<Utc> {
    Utc::now()
}

impl AppState {
    pub fn new(
        store: Store,
        platform: Arc<dyn Platform>,
        data_dir: PathBuf,
        startup_error: Option<String>,
    ) -> Result<Self, String> {
        let data = store.load().map_err(|e| e.to_string())?;
        let settings = store.load_settings().map_err(|e| e.to_string())?;
        Ok(Self {
            data,
            settings,
            store,
            platform,
            data_dir,
            undo: None,
            toast: None,
            brief: None,
            db_error: startup_error,
            next_toast_id: 1,
            pulse: HashMap::new(),
            brief_snooze_until: None,
            last_settings_save: Instant::now(),
            settings_dirty: false,
            review_range: ReviewRange::Week,
        })
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("fleeting.db")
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

    /// 窗口位置等高频变化的设置：标记脏，由 `tick` 节流写入。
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

    pub fn undo_remaining_ms(&self) -> i64 {
        self.undo
            .as_ref()
            .map(|u| {
                (u.deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs_f64()
                    * 1000.0) as i64
            })
            .unwrap_or(0)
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

    /// 应用界面提交的设置修改：写库，并让开机自启真实生效。
    pub fn apply_settings(&mut self, input: SettingsInput) -> Result<(), String> {
        let mut next = self.settings.clone();
        next.autostart = input.autostart;
        next.morning_brief = input.morning_brief;
        next.notifications = input.notifications;
        next.close_to_tray = input.close_to_tray;
        next.desktop_card = input.desktop_card;
        next.card_topmost = input.card_topmost;
        next.theme = input.theme_mode();
        let old = std::mem::replace(&mut self.settings, next);
        if old.autostart != self.settings.autostart {
            if let Err(e) = self.platform.set_autostart(self.settings.autostart) {
                tracing::error!("开机自启设置失败：{e}");
                // 整次设置变更视为一个事务：开机自启失败时，其余开关也一并回滚，
                // 避免界面显示的是内存中的临时值、重启后又悄悄变回去。
                self.settings = old;
                self.error_toast(e.clone());
                return Err(e);
            }
        }
        self.save_settings();
        Ok(())
    }

    pub fn settings_view(&self) -> SettingsView {
        let theme = match self.settings.theme {
            ThemeMode::Auto => "auto",
            ThemeMode::Fixed(DayPhase::Dawn) => "dawn",
            ThemeMode::Fixed(DayPhase::Day) => "day",
            ThemeMode::Fixed(DayPhase::Dusk) => "dusk",
            ThemeMode::Fixed(DayPhase::Night) => "night",
        };
        SettingsView {
            autostart: self.settings.autostart,
            morning_brief: self.settings.morning_brief,
            notifications: self.settings.notifications,
            close_to_tray: self.settings.close_to_tray,
            desktop_card: self.settings.desktop_card,
            card_topmost: self.settings.card_topmost,
            theme: theme.to_string(),
            phase_label: self.phase().label().to_string(),
            phase_key: phase_key(self.phase()).to_string(),
            main_window: self.settings.main_window.map(|g| WindowGeometryView {
                x: g.x,
                y: g.y,
                w: g.w,
                h: g.h,
            }),
            card_pos: self
                .settings
                .card_pos
                .map(|(x, y)| CardPositionView { x, y }),
        }
    }

    /// 主窗口位置/大小（逻辑像素），用于下次打开恢复。
    pub fn save_main_geometry(&mut self, geom: WinGeom) {
        self.settings.main_window = Some(geom);
        self.mark_settings_dirty();
    }

    /// 桌面卡片左上角（物理像素）。
    pub fn save_card_pos(&mut self, x: f32, y: f32) {
        self.settings.card_pos = Some((x, y));
        self.mark_settings_dirty();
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
        if let Err(e) = self.platform.notify(
            &NoteKind::Brief,
            &format!("{} · 晨间简报", fleeting_platform::APP_NAME),
            &format!("{}\n{}", b.headline(), b.body()),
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

    // ---------- 调度（由后台线程节拍驱动） ----------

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

    /// 清理过期 toast/撤销/脉冲；触发到点提醒并合并历史积压；跨天重新生成简报。
    pub fn tick(&mut self) {
        let t = now();
        if self
            .undo
            .as_ref()
            .is_some_and(|u| Instant::now() >= u.deadline)
        {
            self.undo = None;
        }
        if self.toast.as_ref().is_some_and(|m| m.remaining_ms() <= 0) {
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
                match self
                    .platform
                    .notify(&NoteKind::Reminders(due.clone()), &title, &body)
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
        self.tick_settings();
    }

    /// 节流写入窗口位置等设置。
    pub fn tick_settings(&mut self) {
        if self.settings_dirty && self.last_settings_save.elapsed() > Duration::from_millis(800) {
            self.save_settings();
        }
    }

    pub fn set_review_range(&mut self, key: &str) -> bool {
        match ReviewRange::parse(key) {
            Some(r) => {
                self.review_range = r;
                true
            }
            None => false,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        build_snapshot(self)
    }

    /// 设置通知测试：与调度层共用同一平台通知入口。
    pub fn send_test_notification(&self) -> Result<(), String> {
        self.platform.notify(
            &NoteKind::Brief,
            &format!("{} · 测试通知", fleeting_platform::APP_NAME),
            "通知工作正常。到点提醒与晨间简报会像这样出现。",
        )
    }
}

fn phase_key(p: DayPhase) -> &'static str {
    match p {
        DayPhase::Dawn => "dawn",
        DayPhase::Day => "day",
        DayPhase::Dusk => "dusk",
        DayPhase::Night => "night",
    }
}

// 供外部命令层构造错误提示。
impl From<CoreError> for ServiceError {
    fn from(value: CoreError) -> Self {
        ServiceError::Message(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn temp_state() -> (AppState, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "fleeting-service-test-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("fleeting.db")).unwrap();
        let platform = fleeting_platform::create(Arc::new(|_| {}));
        let state = AppState::new(store, platform, dir.clone(), None).unwrap();
        (state, dir)
    }

    #[test]
    fn create_advance_and_undo_roundtrip() {
        let (mut state, dir) = temp_state();
        state.seed_demo();
        let flow_id = state.data.flows[0].id;

        state.create_task("测试任务", Some(flow_id)).unwrap();
        let task = state
            .data
            .tasks
            .iter()
            .find(|t| t.title == "测试任务")
            .cloned()
            .unwrap();
        assert_eq!(task.step_index, 0);

        state.advance(task.id);
        let after = state.data.tasks.iter().find(|t| t.id == task.id).unwrap();
        assert_eq!(after.step_index, 1);
        assert!(state.can_undo());

        state.undo();
        let undone = state.data.tasks.iter().find(|t| t.id == task.id).unwrap();
        assert_eq!(undone.step_index, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn flow_validation_and_repeating_reminder() {
        let (mut state, dir) = temp_state();
        let draft = FlowDraft {
            id: None,
            name: "测试流程".into(),
            steps: vec![Step::new("第一步", 60), Step::new("第二步", 120)],
        };
        state.save_flow(&draft).unwrap();
        assert!(state.data.flows.iter().any(|f| f.name == "测试流程"));

        let bad = FlowDraft {
            id: None,
            name: "坏流程".into(),
            steps: vec![Step::new("", 60)],
        };
        assert!(state.save_flow(&bad).is_err());

        let time = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        state.add_reminder("吃药", time, Repeat::Daily).unwrap();
        let reminder = state
            .data
            .reminders
            .iter()
            .find(|r| r.title == "吃药")
            .cloned()
            .unwrap();
        let before = reminder.next_due;

        state.complete_reminder(reminder.id);
        let after = state
            .data
            .reminders
            .iter()
            .find(|r| r.id == reminder.id)
            .unwrap();
        assert!(after.next_due > before);
        assert!(after.done_at.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_are_persisted() {
        let (mut state, dir) = temp_state();
        let input = SettingsInput {
            autostart: false,
            morning_brief: false,
            notifications: true,
            close_to_tray: true,
            desktop_card: true,
            card_topmost: false,
            theme: "night".into(),
        };
        state.apply_settings(input).unwrap();
        assert_eq!(state.settings.theme, ThemeMode::Fixed(DayPhase::Night));
        assert!(!state.settings.morning_brief);

        let store = Store::open(&dir.join("fleeting.db")).unwrap();
        let loaded = store.load_settings().unwrap();
        assert_eq!(loaded.theme, ThemeMode::Fixed(DayPhase::Night));
        assert!(!loaded.morning_brief);
        assert!(!loaded.card_topmost);
        let _ = std::fs::remove_dir_all(dir);
    }
}
