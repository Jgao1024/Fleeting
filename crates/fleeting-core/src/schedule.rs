//! 本地时区相关的时间计算。所有函数都以泛型时区传入，测试时可用固定偏移。

use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveTime, TimeZone, Utc};

use crate::model::Repeat;

pub fn local_date<Tz: TimeZone>(t: DateTime<Utc>, tz: &Tz) -> NaiveDate {
    t.with_timezone(tz).date_naive()
}

/// 本地日期 + 时刻 → UTC。处理夏令时空档（顺延一小时）与重复（取较早）。
pub fn at_local<Tz: TimeZone>(date: NaiveDate, time: NaiveTime, tz: &Tz) -> DateTime<Utc> {
    let naive = date.and_time(time);
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(t) => t.with_timezone(&Utc),
        LocalResult::Ambiguous(a, _) => a.with_timezone(&Utc),
        LocalResult::None => tz
            .from_local_datetime(&(naive + Duration::hours(1)))
            .earliest()
            .map(|t| t.with_timezone(&Utc))
            .unwrap_or_else(|| DateTime::from_naive_utc_and_offset(naive, Utc)),
    }
}

pub fn start_of_day<Tz: TimeZone>(date: NaiveDate, tz: &Tz) -> DateTime<Utc> {
    at_local(date, NaiveTime::MIN, tz)
}

fn day_allowed(repeat: Repeat, date: NaiveDate) -> bool {
    match repeat {
        Repeat::Once | Repeat::Daily => true,
        Repeat::Weekdays => date.weekday().number_from_monday() <= 5,
    }
}

/// 严格晚于 `after` 的下一个 occurrence。
pub fn next_occurrence_after<Tz: TimeZone>(
    time: NaiveTime,
    repeat: Repeat,
    after: DateTime<Utc>,
    tz: &Tz,
) -> DateTime<Utc> {
    let mut date = local_date(after, tz);
    for _ in 0..15 {
        if day_allowed(repeat, date) {
            let cand = at_local(date, time, tz);
            if cand > after {
                return cand;
            }
        }
        date = date.succ_opt().unwrap_or(date);
    }
    // 理论上不会到这里；兜底为 24 小时后。
    after + Duration::hours(24)
}

/// 明天 10:00（本地时区）。
pub fn tomorrow_at<Tz: TimeZone>(now: DateTime<Utc>, hour: u32, tz: &Tz) -> DateTime<Utc> {
    let tomorrow = local_date(now, tz).succ_opt().unwrap_or_default();
    let t = NaiveTime::from_hms_opt(hour, 0, 0).unwrap_or(NaiveTime::MIN);
    at_local(tomorrow, t, tz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(8 * 3600).unwrap()
    }
    fn local(y: i32, m: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        at_local(
            NaiveDate::from_ymd_opt(y, m, d).unwrap(),
            NaiveTime::from_hms_opt(h, mi, 0).unwrap(),
            &tz(),
        )
    }

    #[test]
    fn once_passed_goes_to_tomorrow() {
        let now = local(2025, 10, 24, 10, 45);
        let t = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        assert_eq!(
            next_occurrence_after(t, Repeat::Once, now, &tz()),
            local(2025, 10, 25, 9, 0)
        );
    }

    #[test]
    fn today_future_stays_today() {
        let now = local(2025, 10, 24, 10, 45);
        let t = NaiveTime::from_hms_opt(11, 30, 0).unwrap();
        assert_eq!(
            next_occurrence_after(t, Repeat::Daily, now, &tz()),
            local(2025, 10, 24, 11, 30)
        );
    }

    #[test]
    fn weekdays_skip_weekend() {
        // 2025-10-24 是周五
        let now = local(2025, 10, 24, 18, 0);
        let t = NaiveTime::from_hms_opt(17, 30, 0).unwrap();
        assert_eq!(
            next_occurrence_after(t, Repeat::Weekdays, now, &tz()),
            local(2025, 10, 27, 17, 30)
        );
    }

    #[test]
    fn tomorrow_ten() {
        let now = local(2025, 10, 24, 23, 59);
        assert_eq!(tomorrow_at(now, 10, &tz()), local(2025, 10, 25, 10, 0));
        let early = local(2025, 10, 25, 0, 30);
        assert_eq!(tomorrow_at(early, 10, &tz()), local(2025, 10, 26, 10, 0));
    }
}
