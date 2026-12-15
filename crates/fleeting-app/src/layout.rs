//! 窗口摆放的纯几何计算（逻辑像素），不依赖任何窗口系统，便于单元测试。

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};

pub const MAIN_W: f32 = 1120.0;
pub const MAIN_H: f32 = 700.0;
pub const MAIN_MIN_W: f32 = 760.0;
pub const MAIN_MIN_H: f32 = 520.0;
/// 桌面卡片可见宽度；窗口比它宽两侧各 `CARD_PAD`，用来画投影。
pub const DESKTOP_CARD_W: f32 = 336.0;
pub const TRAY_CARD_W: f32 = 376.0;
pub const CARD_PAD: f32 = 12.0;
pub const GAP: f32 = 16.0;

/// 桌面卡片窗口的默认位置：可见卡片左上角约 (26, 18)。
pub fn default_card_pos(work: Rect) -> Pos2 {
    work.min + vec2(26.0 - CARD_PAD, 18.0 - CARD_PAD)
}

pub fn card_window_size(height: f32) -> Vec2 {
    vec2(DESKTOP_CARD_W + CARD_PAD * 2.0, height + CARD_PAD * 2.0)
}

/// 选择包含 `p` 的工作区；没有则选距离最近的；列表为空返回 `fallback`。
pub fn pick_work_area(areas: &[Rect], p: Pos2, fallback: Rect) -> Rect {
    if let Some(a) = areas.iter().find(|a| a.contains(p)) {
        return *a;
    }
    areas
        .iter()
        .min_by(|a, b| {
            let da = (a.center() - p).length_sq();
            let db = (b.center() - p).length_sq();
            da.total_cmp(&db)
        })
        .copied()
        .unwrap_or(fallback)
}

/// 把窗口夹回工作区内；窗口比工作区大时贴左上。
pub fn clamp_into(work: Rect, size: Vec2, pos: Pos2) -> Pos2 {
    let max_x = (work.right() - size.x).max(work.left());
    let max_y = (work.bottom() - size.y).max(work.top());
    pos2(
        pos.x.clamp(work.left(), max_x),
        pos.y.clamp(work.top(), max_y),
    )
}

/// 首次打开：卡片在左、主窗口在右并排；没有卡片时主窗口居中。
pub fn initial_main_rect(work: Rect, card_visible: bool) -> Rect {
    let h = MAIN_H.min((work.height() - 2.0 * GAP).max(MAIN_MIN_H));
    let y = work.top()
        + ((work.height() - h) / 2.0).max(GAP.min(work.height() / 2.0 - h / 2.0).max(0.0));
    if !card_visible {
        let w = MAIN_W.min((work.width() - 2.0 * GAP).max(MAIN_MIN_W));
        let x = work.left() + ((work.width() - w) / 2.0).max(0.0);
        return Rect::from_min_size(pos2(x, y), vec2(w, h));
    }
    let card_right = work.left() + 26.0 + DESKTOP_CARD_W;
    let x = card_right + GAP;
    let avail = work.right() - GAP - x;
    let w = avail.clamp(MAIN_MIN_W, MAIN_W);
    let x = x.min(work.right() - GAP - w).max(work.left());
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// 桌面卡片的可见区域（去掉投影留白）。
pub fn card_visible_rect(window_pos: Pos2, window_size: Vec2) -> Rect {
    Rect::from_min_size(window_pos, window_size).shrink(CARD_PAD)
}

/// 如果主窗口与桌面卡片重叠，把主窗口移到卡片右侧（必要时缩窄）。
pub fn avoid_overlap(main: Rect, card: Rect, work: Rect) -> Rect {
    if !main.intersects(card) {
        return main;
    }
    let x = card.right() + GAP;
    let avail = work.right() - GAP - x;
    if avail < MAIN_MIN_W {
        return main; // 空间不足，放弃自动让位
    }
    let w = main.width().min(avail).max(MAIN_MIN_W);
    Rect::from_min_size(pos2(x, main.top()), vec2(w, main.height()))
}

/// 托盘卡片：贴工作区右下角，右边距 14，任务栏上方 10。
pub fn tray_card_pos(work: Rect, size: Vec2) -> Pos2 {
    pos2(
        work.right() - 14.0 - size.x + CARD_PAD,
        work.bottom() - 10.0 - size.y + CARD_PAD,
    )
}

/// toast：工作区底部居中，距底 24。
pub fn toast_pos(work: Rect, size: Vec2) -> Pos2 {
    pos2(
        work.center().x - size.x / 2.0,
        work.bottom() - 24.0 - size.y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1032.0))
    }

    #[test]
    fn side_by_side_without_overlap() {
        let main = initial_main_rect(work(), true);
        let card = card_visible_rect(default_card_pos(work()), card_window_size(400.0));
        assert!(!main.intersects(card));
        assert_eq!(main.width(), MAIN_W);
        assert!(main.right() <= work().right());
    }

    #[test]
    fn narrow_screen_shrinks_main() {
        let w = Rect::from_min_size(pos2(0.0, 0.0), vec2(1366.0, 728.0));
        let main = initial_main_rect(w, true);
        assert!(main.right() <= w.right());
        assert!(main.width() < MAIN_W && main.width() >= MAIN_MIN_W);
        assert!(main.bottom() <= w.bottom());
    }

    #[test]
    fn centered_without_card() {
        let main = initial_main_rect(work(), false);
        assert!((main.center().x - work().center().x).abs() < 1.0);
    }

    #[test]
    fn clamp_pulls_back_offscreen_windows() {
        let p = clamp_into(work(), vec2(1120.0, 700.0), pos2(5000.0, -300.0));
        assert_eq!(p, pos2(800.0, 0.0));
        // 比工作区还大时贴左上
        let p = clamp_into(work(), vec2(3000.0, 2000.0), pos2(40.0, 40.0));
        assert_eq!(p, pos2(0.0, 0.0));
    }

    #[test]
    fn overlapping_main_moves_right_of_card() {
        let card = card_visible_rect(default_card_pos(work()), card_window_size(400.0));
        let main = Rect::from_min_size(pos2(100.0, 100.0), vec2(1120.0, 700.0));
        let moved = avoid_overlap(main, card, work());
        assert!(!moved.intersects(card));
        assert_eq!(moved.height(), 700.0);
    }

    #[test]
    fn picks_monitor_containing_point_or_nearest() {
        let a = Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1000.0));
        let b = Rect::from_min_size(pos2(1920.0, 0.0), vec2(1280.0, 1000.0));
        assert_eq!(pick_work_area(&[a, b], pos2(2500.0, 10.0), a), b);
        assert_eq!(pick_work_area(&[a, b], pos2(-400.0, 10.0), b), a);
        assert_eq!(pick_work_area(&[], pos2(0.0, 0.0), b), b);
    }

    #[test]
    fn tray_card_hugs_bottom_right() {
        let size = vec2(TRAY_CARD_W + CARD_PAD * 2.0, 420.0 + CARD_PAD * 2.0);
        let p = tray_card_pos(work(), size);
        let vis = card_visible_rect(p, size);
        assert_eq!(vis.right(), work().right() - 14.0);
        assert_eq!(vis.bottom(), work().bottom() - 10.0);
    }
}
