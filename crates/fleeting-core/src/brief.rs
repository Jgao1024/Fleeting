//! 晨间简报：今天要推进几件、几条提醒、最急的是什么。

use chrono::{DateTime, TimeZone, Timelike, Utc};

use crate::fmt;
use crate::model::Data;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Urgent {
    pub title: String,
    pub step: String,
    pub overdue: bool,
    /// `已超时 2 小时 15 分` 或 `今天 16:30 到期`
    pub when: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brief {
    pub tasks: usize,
    pub reminders: usize,
    pub overdue: usize,
    pub urgent: Option<Urgent>,
}

impl Brief {
    pub fn compute<Tz: TimeZone>(data: &Data, now: DateTime<Utc>, tz: &Tz) -> Brief {
        let active = data.active_tasks();
        let urgent = active.first().map(|t| {
            let overdue = t.is_overdue(now);
            Urgent {
                title: t.title.clone(),
                step: t.current_step().name.clone(),
                overdue,
                when: if overdue {
                    fmt::remaining(t.due_at, now)
                } else {
                    format!("{} 到期", fmt::due_label(t.due_at, now, tz))
                },
            }
        });
        Brief {
            tasks: active.len(),
            reminders: data.today_reminders(now, tz).len(),
            overdue: data.overdue_count(now),
            urgent,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tasks == 0 && self.reminders == 0
    }

    /// 通知标题：`今天 3 件要推进、2 条提醒`
    pub fn headline(&self) -> String {
        if self.is_empty() {
            "今天没有要推进的事项".to_string()
        } else {
            format!("今天 {} 件要推进、{} 条提醒", self.tasks, self.reminders)
        }
    }

    /// 通知正文：超时数量 + 最急事项。
    pub fn body(&self) -> String {
        match &self.urgent {
            Some(u) => {
                let mut s = String::new();
                if self.overdue > 0 {
                    s.push_str(&format!("{} 件已超时。", self.overdue));
                }
                s.push_str(&format!("最急：「{}」· {}，{}。", u.title, u.step, u.when));
                s
            }
            None if self.reminders > 0 => format!("有 {} 条提醒等你处理。", self.reminders),
            None => "可以新建一个流程任务，或者好好休息。".to_string(),
        }
    }

    /// 顶部简报条文案。
    pub fn banner(&self, hour: u32) -> String {
        let greet = match hour {
            5..=10 => "早上好",
            11..=12 => "中午好",
            13..=17 => "下午好",
            _ => "晚上好",
        };
        if self.is_empty() {
            return format!("{}。今天没有要推进的事项。", greet);
        }
        let mut s = format!("{}。{}", greet, self.headline());
        if let Some(u) = &self.urgent {
            s.push_str(&format!(
                "；最急的是「{}」· {}，{}。",
                u.title, u.step, u.when
            ));
        } else {
            s.push('。');
        }
        s
    }
}

pub fn local_hour<Tz: TimeZone>(now: DateTime<Utc>, tz: &Tz) -> u32 {
    now.with_timezone(tz).hour()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Repeat, Step};
    use crate::ops::FlowDraft;
    use crate::schedule::at_local;
    use chrono::{Duration, FixedOffset, NaiveDate, NaiveTime};

    #[test]
    fn brief_counts_and_urgent() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let now = at_local(
            NaiveDate::from_ymd_opt(2025, 10, 24).unwrap(),
            NaiveTime::from_hms_opt(10, 45, 0).unwrap(),
            &tz,
        );
        let mut d = Data::default();
        d.save_flow(
            &FlowDraft {
                id: None,
                name: "F".into(),
                steps: vec![Step::new("确认方案需求", 240), Step::new("报价", 60)],
            },
            now,
        )
        .unwrap();
        let fid = d.flows[0].id;
        d.create_task("华东制造", Some(fid), now - Duration::minutes(240 + 135))
            .unwrap();
        d.create_task("恒远物流", Some(fid), now).unwrap();
        d.add_reminder(
            "发合同",
            NaiveTime::from_hms_opt(11, 30, 0).unwrap(),
            Repeat::Once,
            now,
            &tz,
        )
        .unwrap();
        let b = Brief::compute(&d, now, &tz);
        assert_eq!((b.tasks, b.reminders, b.overdue), (2, 1, 1));
        let u = b.urgent.as_ref().unwrap();
        assert_eq!(u.title, "华东制造");
        assert!(u.overdue && u.when == "已超时 2 小时 15 分");
        assert_eq!(b.headline(), "今天 2 件要推进、1 条提醒");
        assert!(b.banner(10).starts_with("早上好。今天 2 件要推进"));
        assert!(Brief::compute(&Data::default(), now, &tz).is_empty());
    }
}
