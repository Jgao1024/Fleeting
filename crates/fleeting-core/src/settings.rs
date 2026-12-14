use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// 一天中的四个时段，对应四套配色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DayPhase {
    /// 05:00–09:00 清晨
    Dawn,
    /// 09:00–17:00 白天（设计稿原配色：暖纸 + 墨绿 + 朱砂）
    Day,
    /// 17:00–20:00 黄昏
    Dusk,
    /// 20:00–05:00 夜晚
    Night,
}

impl DayPhase {
    pub const ALL: [DayPhase; 4] = [
        DayPhase::Dawn,
        DayPhase::Day,
        DayPhase::Dusk,
        DayPhase::Night,
    ];
    pub fn from_hour(hour: u32) -> DayPhase {
        match hour {
            5..=8 => DayPhase::Dawn,
            9..=16 => DayPhase::Day,
            17..=19 => DayPhase::Dusk,
            _ => DayPhase::Night,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            DayPhase::Dawn => "清晨",
            DayPhase::Day => "白天",
            DayPhase::Dusk => "黄昏",
            DayPhase::Night => "夜晚",
        }
    }
}

/// 配色模式：自动随时间切换，或固定某一套。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Auto,
    Fixed(DayPhase),
}

impl ThemeMode {
    pub fn resolve(self, hour: u32) -> DayPhase {
        match self {
            ThemeMode::Auto => DayPhase::from_hour(hour),
            ThemeMode::Fixed(p) => p,
        }
    }
}

/// 窗口位置与大小（逻辑像素）。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WinGeom {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub autostart: bool,
    pub morning_brief: bool,
    pub notifications: bool,
    pub close_to_tray: bool,
    pub desktop_card: bool,
    pub card_topmost: bool,
    pub theme: ThemeMode,
    pub last_brief_date: Option<NaiveDate>,
    pub main_window: Option<WinGeom>,
    pub card_pos: Option<(f32, f32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: false,
            morning_brief: true,
            notifications: true,
            close_to_tray: true,
            desktop_card: true,
            card_topmost: true,
            theme: ThemeMode::Auto,
            last_brief_date: None,
            main_window: None,
            card_pos: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_cover_24_hours() {
        assert_eq!(DayPhase::from_hour(4), DayPhase::Night);
        assert_eq!(DayPhase::from_hour(5), DayPhase::Dawn);
        assert_eq!(DayPhase::from_hour(8), DayPhase::Dawn);
        assert_eq!(DayPhase::from_hour(9), DayPhase::Day);
        assert_eq!(DayPhase::from_hour(16), DayPhase::Day);
        assert_eq!(DayPhase::from_hour(17), DayPhase::Dusk);
        assert_eq!(DayPhase::from_hour(19), DayPhase::Dusk);
        assert_eq!(DayPhase::from_hour(20), DayPhase::Night);
        assert_eq!(DayPhase::from_hour(0), DayPhase::Night);
    }

    #[test]
    fn fixed_theme_ignores_hour() {
        assert_eq!(ThemeMode::Fixed(DayPhase::Dusk).resolve(3), DayPhase::Dusk);
        assert_eq!(ThemeMode::Auto.resolve(3), DayPhase::Night);
    }
}
