//! SQLite 持久化：迁移、读取、按差异事务写入。

use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, NaiveTime, Utc};
use fleeting_core::{Data, DoneEntry, DoneKind, Flow, Id, Reminder, Repeat, Settings, Step, Task};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("数据库错误：{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("数据损坏：{0}")]
    Corrupt(String),
    #[error("无法创建数据目录：{0}")]
    Io(#[from] std::io::Error),
}

type Result<T> = std::result::Result<T, StoreError>;

/// 迁移列表：下标 + 1 即目标 schema 版本。只能追加，不能修改旧项。
const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE flows (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    steps TEXT NOT NULL,
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    flow_id TEXT,
    flow_name TEXT NOT NULL,
    steps TEXT NOT NULL,
    step_index INTEGER NOT NULL,
    due_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    completed_at INTEGER
);
CREATE INDEX idx_tasks_active_due ON tasks (completed_at, due_at);
CREATE TABLE reminders (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    time TEXT NOT NULL,
    repeat TEXT NOT NULL,
    next_due INTEGER NOT NULL,
    done_at INTEGER,
    notified_due INTEGER,
    snooze_until INTEGER,
    created_at INTEGER NOT NULL
);
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#,
    // v2：完成记录（用于「回顾」），并把已有的已完成任务 / 单次提醒回填进去。
    r#"
CREATE TABLE done_log (
    id TEXT PRIMARY KEY,
    at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT NOT NULL
);
CREATE INDEX idx_done_log_at ON done_log (at);
INSERT INTO done_log (id, at, kind, ref_id, title, detail)
    SELECT id, completed_at, 'task', id, title, flow_name FROM tasks WHERE completed_at IS NOT NULL;
INSERT INTO done_log (id, at, kind, ref_id, title, detail)
    SELECT id, done_at, 'reminder', id, title, '单次' FROM reminders WHERE done_at IS NOT NULL;
"#,
];

pub struct Store {
    conn: Connection,
}

fn ts(t: DateTime<Utc>) -> i64 {
    t.timestamp()
}
fn from_ts(v: i64) -> Result<DateTime<Utc>> {
    DateTime::from_timestamp(v, 0).ok_or_else(|| StoreError::Corrupt(format!("时间戳 {v} 无效")))
}
fn opt_from_ts(v: Option<i64>) -> Result<Option<DateTime<Utc>>> {
    v.map(from_ts).transpose()
}
fn parse_id(s: &str) -> Result<Id> {
    Id::parse_str(s).map_err(|_| StoreError::Corrupt(format!("ID {s} 无效")))
}
fn parse_steps(s: &str) -> Result<Vec<Step>> {
    serde_json::from_str(s).map_err(|e| StoreError::Corrupt(format!("步骤数据无效：{e}")))
}
fn steps_json(steps: &[Step]) -> String {
    serde_json::to_string(steps).unwrap_or_else(|_| "[]".into())
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Store> {
        // journal_mode 会返回一行结果，用 query_row 读掉。
        let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let mut store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_version",
                [],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);",
        )?;
        let current = self.schema_version()? as usize;
        if current > MIGRATIONS.len() {
            return Err(StoreError::Corrupt(format!(
                "数据库版本 {current} 高于程序支持的 {}，请升级程序",
                MIGRATIONS.len()
            )));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_version (version) VALUES (?1)",
                [i as i64 + 1],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    // ---------- 读取 ----------

    pub fn load(&self) -> Result<Data> {
        let mut flows = Vec::new();
        {
            let mut st = self
                .conn
                .prepare("SELECT id, name, steps, created_at FROM flows ORDER BY position")?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?;
            for row in rows {
                let (id, name, steps, created) = row?;
                flows.push(Flow {
                    id: parse_id(&id)?,
                    name,
                    steps: parse_steps(&steps)?,
                    created_at: from_ts(created)?,
                });
            }
        }
        let mut tasks = Vec::new();
        {
            let mut st = self.conn.prepare(
                "SELECT id, title, flow_id, flow_name, steps, step_index, due_at, created_at, completed_at
                 FROM tasks ORDER BY created_at, id",
            )?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, Option<i64>>(8)?,
                ))
            })?;
            for row in rows {
                let (id, title, flow_id, flow_name, steps, idx, due, created, done) = row?;
                let steps = parse_steps(&steps)?;
                if steps.is_empty() {
                    return Err(StoreError::Corrupt(format!("任务「{title}」没有步骤")));
                }
                tasks.push(Task {
                    id: parse_id(&id)?,
                    title,
                    flow_id: flow_id.as_deref().map(parse_id).transpose()?,
                    flow_name,
                    step_index: (idx.max(0) as usize).min(steps.len() - 1),
                    steps,
                    due_at: from_ts(due)?,
                    created_at: from_ts(created)?,
                    completed_at: opt_from_ts(done)?,
                });
            }
        }
        let mut reminders = Vec::new();
        {
            let mut st = self.conn.prepare(
                "SELECT id, title, time, repeat, next_due, done_at, notified_due, snooze_until, created_at
                 FROM reminders ORDER BY created_at, id",
            )?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            })?;
            for row in rows {
                let (id, title, time, repeat, next_due, done, notified, snooze, created) = row?;
                reminders.push(Reminder {
                    id: parse_id(&id)?,
                    title,
                    time: NaiveTime::parse_from_str(&time, "%H:%M")
                        .map_err(|_| StoreError::Corrupt(format!("提醒时间 {time} 无效")))?,
                    repeat: Repeat::parse(&repeat)
                        .ok_or_else(|| StoreError::Corrupt(format!("重复方式 {repeat} 无效")))?,
                    next_due: from_ts(next_due)?,
                    done_at: opt_from_ts(done)?,
                    notified_due: opt_from_ts(notified)?,
                    snooze_until: opt_from_ts(snooze)?,
                    created_at: from_ts(created)?,
                });
            }
        }
        let mut done = Vec::new();
        {
            let mut st = self.conn.prepare(
                "SELECT id, at, kind, ref_id, title, detail FROM done_log ORDER BY rowid",
            )?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            for row in rows {
                let (id, at, kind, ref_id, title, detail) = row?;
                done.push(DoneEntry {
                    id: parse_id(&id)?,
                    at: from_ts(at)?,
                    kind: DoneKind::parse(&kind)
                        .ok_or_else(|| StoreError::Corrupt(format!("完成记录类型 {kind} 无效")))?,
                    ref_id: parse_id(&ref_id)?,
                    title,
                    detail,
                });
            }
        }
        Ok(Data {
            flows,
            tasks,
            reminders,
            done,
        })
    }

    pub fn load_settings(&self) -> Result<Settings> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| {
                r.get(0)
            })
            .optional()?;
        match v {
            // 设置损坏时回退默认值，不阻止启动。
            Some(s) => Ok(serde_json::from_str(&s).unwrap_or_default()),
            None => Ok(Settings::default()),
        }
    }

    pub fn save_settings(&mut self, s: &Settings) -> Result<()> {
        let json = serde_json::to_string(s).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [json],
        )?;
        Ok(())
    }

    // ---------- 写入 ----------

    /// 在一个事务里把 `old` → `new` 的差异写入数据库（新增/更新/删除）。
    pub fn save_changes(&mut self, old: &Data, new: &Data) -> Result<()> {
        let tx = self.conn.transaction()?;
        diff_flows(&tx, old, new)?;
        diff_tasks(&tx, old, new)?;
        diff_reminders(&tx, old, new)?;
        diff_done(&tx, old, new)?;
        tx.commit()?;
        Ok(())
    }

    /// 整体替换（用于测试或修复）。
    pub fn replace_all(&mut self, new: &Data) -> Result<()> {
        let old = self.load()?;
        self.save_changes(&old, new)
    }
}

fn diff_flows(tx: &Transaction, old: &Data, new: &Data) -> Result<()> {
    let old_map: HashMap<Id, (usize, &Flow)> = old
        .flows
        .iter()
        .enumerate()
        .map(|(i, f)| (f.id, (i, f)))
        .collect();
    let new_ids: std::collections::HashSet<Id> = new.flows.iter().map(|f| f.id).collect();
    for (id, _) in old_map.iter().filter(|(id, _)| !new_ids.contains(*id)) {
        tx.execute("DELETE FROM flows WHERE id = ?1", [id.to_string()])?;
    }
    for (pos, f) in new.flows.iter().enumerate() {
        if matches!(old_map.get(&f.id), Some((p, of)) if *p == pos && *of == f) {
            continue;
        }
        tx.execute(
            "INSERT INTO flows (id, name, steps, position, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, steps = excluded.steps,
             position = excluded.position, created_at = excluded.created_at",
            params![
                f.id.to_string(),
                f.name,
                steps_json(&f.steps),
                pos as i64,
                ts(f.created_at)
            ],
        )?;
    }
    Ok(())
}

fn diff_tasks(tx: &Transaction, old: &Data, new: &Data) -> Result<()> {
    let old_map: HashMap<Id, &Task> = old.tasks.iter().map(|t| (t.id, t)).collect();
    let new_ids: std::collections::HashSet<Id> = new.tasks.iter().map(|t| t.id).collect();
    for id in old_map.keys().filter(|id| !new_ids.contains(*id)) {
        tx.execute("DELETE FROM tasks WHERE id = ?1", [id.to_string()])?;
    }
    for t in &new.tasks {
        if old_map.get(&t.id) == Some(&t) {
            continue;
        }
        tx.execute(
            "INSERT INTO tasks (id, title, flow_id, flow_name, steps, step_index, due_at, created_at, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, flow_id = excluded.flow_id,
             flow_name = excluded.flow_name, steps = excluded.steps, step_index = excluded.step_index,
             due_at = excluded.due_at, created_at = excluded.created_at, completed_at = excluded.completed_at",
            params![
                t.id.to_string(),
                t.title,
                t.flow_id.map(|i| i.to_string()),
                t.flow_name,
                steps_json(&t.steps),
                t.step_index as i64,
                ts(t.due_at),
                ts(t.created_at),
                t.completed_at.map(ts),
            ],
        )?;
    }
    Ok(())
}

fn diff_reminders(tx: &Transaction, old: &Data, new: &Data) -> Result<()> {
    let old_map: HashMap<Id, &Reminder> = old.reminders.iter().map(|r| (r.id, r)).collect();
    let new_ids: std::collections::HashSet<Id> = new.reminders.iter().map(|r| r.id).collect();
    for id in old_map.keys().filter(|id| !new_ids.contains(*id)) {
        tx.execute("DELETE FROM reminders WHERE id = ?1", [id.to_string()])?;
    }
    for r in &new.reminders {
        if old_map.get(&r.id) == Some(&r) {
            continue;
        }
        tx.execute(
            "INSERT INTO reminders (id, title, time, repeat, next_due, done_at, notified_due, snooze_until, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, time = excluded.time,
             repeat = excluded.repeat, next_due = excluded.next_due, done_at = excluded.done_at,
             notified_due = excluded.notified_due, snooze_until = excluded.snooze_until,
             created_at = excluded.created_at",
            params![
                r.id.to_string(),
                r.title,
                r.time.format("%H:%M").to_string(),
                r.repeat.as_str(),
                ts(r.next_due),
                r.done_at.map(ts),
                r.notified_due.map(ts),
                r.snooze_until.map(ts),
                ts(r.created_at),
            ],
        )?;
    }
    Ok(())
}

/// 完成记录创建后不会被修改，只会新增或（恢复任务时）删除。
fn diff_done(tx: &Transaction, old: &Data, new: &Data) -> Result<()> {
    let old_ids: std::collections::HashSet<Id> = old.done.iter().map(|e| e.id).collect();
    let new_ids: std::collections::HashSet<Id> = new.done.iter().map(|e| e.id).collect();
    for id in old_ids.iter().filter(|id| !new_ids.contains(*id)) {
        tx.execute("DELETE FROM done_log WHERE id = ?1", [id.to_string()])?;
    }
    for e in new.done.iter().filter(|e| !old_ids.contains(&e.id)) {
        tx.execute(
            "INSERT OR REPLACE INTO done_log (id, at, kind, ref_id, title, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                e.id.to_string(),
                ts(e.at),
                e.kind.as_str(),
                e.ref_id.to_string(),
                e.title,
                e.detail
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use fleeting_core::{DayPhase, FlowDraft, ThemeMode, WinGeom};

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(8 * 3600).unwrap()
    }

    fn sample() -> Data {
        let now = DateTime::from_timestamp(1_761_273_900, 0).unwrap();
        let mut d = Data::default();
        d.save_flow(
            &FlowDraft {
                id: None,
                name: "年度续约".into(),
                steps: vec![Step::new("首次联系", 1440), Step::new("确认方案需求", 240)],
            },
            now,
        )
        .unwrap();
        let fid = d.flows[0].id;
        d.create_task("华东制造", Some(fid), now).unwrap();
        d.add_reminder(
            "写日报",
            NaiveTime::from_hms_opt(17, 30, 0).unwrap(),
            Repeat::Weekdays,
            now,
            &tz(),
        )
        .unwrap();
        d
    }

    #[test]
    fn roundtrip_and_diff() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.load().unwrap(), Data::default());
        let mut d = sample();
        s.save_changes(&Data::default(), &d).unwrap();
        assert_eq!(s.load().unwrap(), d);

        // 更新 + 新增 + 删除
        let old = d.clone();
        let now = DateTime::from_timestamp(1_761_280_000, 0).unwrap();
        let id = d.tasks[0].id;
        d.advance_task(id, now, &tz()).unwrap();
        d.advance_task(id, now, &tz()).unwrap();
        let rid = d.reminders[0].id;
        d.delete_reminder(rid).unwrap();
        s.save_changes(&old, &d).unwrap();
        let loaded = s.load().unwrap();
        assert_eq!(loaded, d);
        assert!(loaded.tasks[0].is_done());
        assert!(loaded.reminders.is_empty());
    }

    #[test]
    fn done_log_roundtrip_and_restore_deletes() {
        let mut s = Store::open_in_memory().unwrap();
        let mut d = sample();
        s.save_changes(&Data::default(), &d).unwrap();
        let old = d.clone();
        let now = DateTime::from_timestamp(1_761_280_000, 0).unwrap();
        let id = d.tasks[0].id;
        d.advance_task(id, now, &tz()).unwrap();
        d.advance_task(id, now, &tz()).unwrap();
        let rid = d.reminders[0].id;
        d.complete_reminder(rid, now, &tz()).unwrap();
        s.save_changes(&old, &d).unwrap();
        assert_eq!(d.done.len(), 3);
        assert_eq!(s.load().unwrap(), d);

        let old = d.clone();
        d.restore_task(id, now, &tz()).unwrap();
        assert_eq!(d.done.len(), 2);
        s.save_changes(&old, &d).unwrap();
        assert_eq!(s.load().unwrap(), d);
    }

    #[test]
    fn migration_2_backfills_existing_completions() {
        let dir = std::env::temp_dir().join(format!("fleeting-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("fleeting.db");
        std::fs::create_dir_all(&dir).unwrap();
        {
            // 手工构造一个只迁移到 v1 的旧库
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE schema_version (version INTEGER NOT NULL);")
                .unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.execute("INSERT INTO schema_version (version) VALUES (1)", [])
                .unwrap();
            conn.execute(
                "INSERT INTO tasks VALUES ('7b1d0f5e-0000-4000-8000-000000000001','旧任务',NULL,'年度续约','[{\"name\":\"a\",\"minutes\":30}]',0,100,50,200)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO reminders VALUES ('7b1d0f5e-0000-4000-8000-000000000002','旧提醒','09:00','once',100,300,NULL,NULL,50)",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), 2);
        let d = s.load().unwrap();
        assert_eq!(d.done.len(), 2);
        assert_eq!(d.done[0].kind, DoneKind::Task);
        assert_eq!(d.done[0].title, "旧任务");
        assert_eq!(d.done[1].kind, DoneKind::Reminder);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn flow_order_persists() {
        let mut s = Store::open_in_memory().unwrap();
        let now = DateTime::from_timestamp(1_761_273_900, 0).unwrap();
        let mut d = Data::default();
        for n in ["A", "B", "C"] {
            d.save_flow(
                &FlowDraft {
                    id: None,
                    name: n.into(),
                    steps: vec![Step::new("x", 30)],
                },
                now,
            )
            .unwrap();
        }
        s.save_changes(&Data::default(), &d).unwrap();
        let old = d.clone();
        d.flows.reverse();
        s.save_changes(&old, &d).unwrap();
        let names: Vec<_> = s
            .load()
            .unwrap()
            .flows
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(names, ["C", "B", "A"]);
    }

    #[test]
    fn migrations_are_idempotent_on_disk() {
        let dir = std::env::temp_dir().join(format!("fleeting-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("nested").join("fleeting.db");
        {
            let mut s = Store::open(&path).unwrap();
            assert_eq!(s.schema_version().unwrap(), 2);
            s.save_changes(&Data::default(), &sample()).unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), 2);
        assert_eq!(s.load().unwrap().tasks.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_roundtrip_and_defaults() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.load_settings().unwrap(), Settings::default());
        let st = Settings {
            close_to_tray: false,
            theme: ThemeMode::Fixed(DayPhase::Night),
            main_window: Some(WinGeom {
                x: 1.0,
                y: 2.0,
                w: 1120.0,
                h: 700.0,
            }),
            card_pos: Some((26.0, 18.0)),
            ..Settings::default()
        };
        s.save_settings(&st).unwrap();
        assert_eq!(s.load_settings().unwrap(), st);
        // 旧版本缺少字段时使用默认值
        s.conn
            .execute(
                "UPDATE settings SET value = '{\"autostart\":true}' WHERE key='app'",
                [],
            )
            .unwrap();
        let loaded = s.load_settings().unwrap();
        assert!(loaded.autostart && loaded.close_to_tray);
    }

    #[test]
    fn corrupt_row_reports_error_instead_of_panicking() {
        let s = Store::open_in_memory().unwrap();
        s.conn
            .execute(
                "INSERT INTO flows (id, name, steps, position, created_at) VALUES ('not-a-uuid','x','[]',0,0)",
                [],
            )
            .unwrap();
        assert!(matches!(s.load(), Err(StoreError::Corrupt(_))));
    }
}
