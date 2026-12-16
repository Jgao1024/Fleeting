//! 面向用户的中文时间/时长格式化。

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Timelike, Utc};

use crate::schedule::local_date;

/// 步骤时长：`30 分钟` / `4 小时` / `1 天` / `1 小时 30 分`。
pub fn duration(minutes: u32) -> String {
    if minutes >= 1440 && minutes.is_multiple_of(1440) {
        format!("{} 天", minutes / 1440)
    } else if minutes >= 60 && minutes.is_multiple_of(60) {
        format!("{} 小时", minutes / 60)
    } else if minutes >= 60 {
        format!("{} 小时 {} 分", minutes / 60, minutes % 60)
    } else {
        format!("{} 分钟", minutes)
    }
}

fn span(total_secs: i64) -> String {
    let mins = (total_secs.max(0) + 30) / 60; // 四舍五入到分钟
    let (d, h, m) = (mins / 1440, (mins % 1440) / 60, mins % 60);
    if d > 0 {
        if h > 0 {
            format!("{} 天 {} 小时", d, h)
        } else {
            format!("{} 天", d)
        }
    } else if h > 0 {
        if m > 0 {
            format!("{} 小时 {} 分", h, m)
        } else {
            format!("{} 小时", h)
        }
    } else if m > 0 {
        format!("{} 分", m)
    } else {
        "不到 1 分".to_string()
    }
}

/// `已超时 2 小时 15 分` / `剩 5 小时 45 分`。
pub fn remaining(due: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (due - now).num_seconds();
    if secs < 0 {
        format!("已超时 {}", span(-secs))
    } else {
        format!("剩 {}", span(secs))
    }
}

/// 卡片上更紧凑的超时文案：`超时2小时15分`。
pub fn overdue_short(due: DateTime<Utc>, now: DateTime<Utc>) -> String {
    format!("超时{}", span((now - due).num_seconds()).replace(' ', ""))
}

pub fn hhmm<Tz: TimeZone>(t: DateTime<Utc>, tz: &Tz) -> String {
    let l = t.with_timezone(tz);
    format!("{:02}:{:02}", l.hour(), l.minute())
}

/// `今天 16:30` / `明天 10:45` / `昨天 09:00` / `10月27日 14:00`。
pub fn due_label<Tz: TimeZone>(due: DateTime<Utc>, now: DateTime<Utc>, tz: &Tz) -> String {
    let today = local_date(now, tz);
    let d = local_date(due, tz);
    let day = if d == today {
        "今天".to_string()
    } else if Some(d) == today.succ_opt() {
        "明天".to_string()
    } else if Some(d) == today.pred_opt() {
        "昨天".to_string()
    } else {
        format!("{}月{}日", d.month(), d.day())
    };
    format!("{} {}", day, hhmm(due, tz))
}

pub fn weekday_cn(d: NaiveDate) -> &'static str {
    match d.weekday().number_from_monday() {
        1 => "周一",
        2 => "周二",
        3 => "周三",
        4 => "周四",
        5 => "周五",
        6 => "周六",
        _ => "周日",
    }
}

/// `10月24日 · 周五`
pub fn date_with_weekday(d: NaiveDate) -> String {
    format!("{}月{}日 · {}", d.month(), d.day(), weekday_cn(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, FixedOffset};

    #[test]
    fn durations() {
        assert_eq!(duration(30), "30 分钟");
        assert_eq!(duration(240), "4 小时");
        assert_eq!(duration(1440), "1 天");
        assert_eq!(duration(10080), "7 天");
        assert_eq!(duration(90), "1 小时 30 分");
    }

    #[test]
    fn remaining_text() {
        let now = Utc::now();
        assert_eq!(
            remaining(now - Duration::minutes(135), now),
            "已超时 2 小时 15 分"
        );
        assert_eq!(
            remaining(now + Duration::minutes(345), now),
            "剩 5 小时 45 分"
        );
        assert_eq!(remaining(now + Duration::hours(75), now), "剩 3 天 3 小时");
    }

    #[test]
    fn due_labels() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let now = Utc.with_ymd_and_hms(2025, 10, 24, 2, 45, 0).unwrap(); // 本地 10:45
        let at = |d: i64, h: u32, m: u32| {
            crate::schedule::at_local(
                local_date(now, &tz) + Duration::days(d),
                chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap(),
                &tz,
            )
        };
        assert_eq!(due_label(at(0, 16, 30), now, &tz), "今天 16:30");
        assert_eq!(due_label(at(1, 10, 45), now, &tz), "明天 10:45");
        assert_eq!(due_label(at(3, 14, 0), now, &tz), "10月27日 14:00");
    }
}
