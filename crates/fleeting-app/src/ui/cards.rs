//! 任务卡片的统一绘制：主窗口（大/紧凑）与桌面/托盘卡片（大/紧凑）共用。

use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui};
use fleeting_core::fmt;

use super::widgets::*;
use crate::theme::{font, font_bold, pal};
use crate::view::TaskView;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    MainBig,
    MainRow,
    CardBig,
    CardRow,
}

impl Variant {
    fn height(self) -> f32 {
        match self {
            Variant::MainBig => 120.0,
            Variant::MainRow => 76.0,
            Variant::CardBig => 112.0,
            Variant::CardRow => 90.0,
        }
    }
    fn circle(self) -> f32 {
        match self {
            Variant::MainBig => 48.0,
            Variant::MainRow => 32.0,
            Variant::CardBig => 40.0,
            Variant::CardRow => 30.0,
        }
    }
    fn step_font(self) -> f32 {
        match self {
            Variant::MainBig => 26.0,
            Variant::MainRow => 16.5,
            Variant::CardBig => 22.0,
            Variant::CardRow => 16.0,
        }
    }
    fn is_big(self) -> bool {
        matches!(self, Variant::MainBig | Variant::CardBig)
    }
    fn is_card(self) -> bool {
        matches!(self, Variant::CardBig | Variant::CardRow)
    }
}

#[derive(Default)]
pub struct CardOut {
    pub advance: bool,
    /// 点击了时间胶囊（仅主窗口）：胶囊矩形，用于定位改期菜单。
    pub pill: Option<Rect>,
}

/// `pulse`：0..1，刚流转过的卡片描边脉冲强度。`appear`：0..1 入场进度。
pub fn task_card(ui: &mut Ui, v: &TaskView, variant: Variant, pulse: f32, appear: f32) -> CardOut {
    let p = pal();
    let mut out = CardOut::default();
    let w = ui.available_width();
    let h = variant.height();
    let (rect0, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let slide = (1.0 - appear) * 10.0;
    let base = rect0.translate(vec2(0.0, slide));
    let key = ui.scope_id().with(("task-card", v.id));
    let bg_resp = ui.interact(base, key, Sense::hover());
    let hov = ui
        .ctx()
        .animate_bool_with_time(key.with("h"), bg_resp.hovered(), 0.15);
    let rect = base.translate(vec2(0.0, -hov));
    let a = ease_out(appear);

    let painter = ui.painter().clone();
    let fill = lerp_color(
        p.card
            .gamma_multiply(if variant.is_card() { 0.78 } else { 1.0 }),
        p.card,
        hov,
    );
    if hov > 0.01 || variant.is_big() {
        let sh = egui::Shadow {
            offset: [0, 4 + (2.0 * hov) as i8],
            blur: if variant.is_big() { 16 } else { 10 },
            spread: 0,
            color: Color32::from_black_alpha(
                ((if p.dark { 70.0 } else { 20.0 }) * (0.5 + 0.5 * hov) * a) as u8,
            ),
        };
        painter.add(sh.as_shape(rect, cr(14.0)));
    }
    painter.rect_filled(rect, cr(14.0), with_alpha(fill, a));
    let border = lerp_color(p.line, p.line_strong, hov);
    painter.rect_stroke(
        rect,
        cr(14.0),
        Stroke::new(1.0, with_alpha(border, a)),
        StrokeKind::Inside,
    );
    if pulse > 0.0 {
        let c = if v.overdue { p.amber } else { p.jade };
        painter.rect_stroke(
            rect,
            cr(14.0),
            Stroke::new(2.0, with_alpha(c, pulse)),
            StrokeKind::Inside,
        );
    }
    if variant.is_big() {
        // P1 顶部的朱砂细线
        let bar = Rect::from_min_size(rect.min + vec2(18.0, 0.0), vec2(rect.width() - 36.0, 2.5));
        painter.rect_filled(bar, cr(2.0), with_alpha(p.accent, 0.85 * a));
    }

    // 圆圈
    let cs = variant.circle();
    let cpos = pos2(
        rect.left() + 18.0,
        rect.center().y - cs / 2.0 + if variant.is_big() { 2.0 } else { 0.0 },
    );
    let crect = Rect::from_min_size(cpos, vec2(cs, cs));
    let cresp = ui.interact(crect, key.with("circle"), Sense::click());
    paint_check_circle(ui, &cresp, crect, cs);
    if cresp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if cresp.clicked() {
        out.advance = true;
    }
    cresp.on_hover_text("完成当前步骤");

    let x0 = crect.right() + 16.0;
    let right = rect.right() - 16.0;

    // 右侧时间胶囊
    let (pill_text, sub_text) = if v.overdue {
        (
            if variant.is_card() {
                v.overdue_short.clone()
            } else {
                v.remaining.clone()
            },
            format!("{} 到期", v.due_label),
        )
    } else {
        (v.due_label.clone(), v.remaining.clone())
    };
    let (pfg, pbg) = if v.overdue {
        (p.amber, p.amber_soft)
    } else {
        (p.ink2, p.paper2)
    };
    let is_card = variant.is_card();
    let pill_text = if is_card {
        pill_text.replace(' ', "")
    } else {
        pill_text
    };
    let pf = font_bold(if is_card { 11.5 } else { 12.5 });
    let pw = text_width(ui.painter(), &pill_text, pf) + if is_card { 18.0 } else { 40.0 };
    let pill_y = if variant.is_card() {
        rect.top() + 12.0
    } else if variant.is_big() {
        rect.top() + 22.0
    } else {
        rect.top() + 14.0
    };
    let prect = Rect::from_min_size(
        pos2(right - pw, pill_y),
        vec2(pw, if is_card { 24.0 } else { 28.0 }),
    );
    let clickable = !variant.is_card();
    let presp = ui.interact(
        prect,
        key.with("pill"),
        if clickable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    paint_pill(
        ui,
        &presp,
        prect,
        if is_card { None } else { Some(Icon::Clock) },
        &pill_text,
        pfg,
        pbg,
        clickable,
    );
    if clickable {
        presp.clone().on_hover_text("点击改期");
        if presp.clicked() {
            out.pill = Some(prect);
        }
    }
    if !variant.is_card() {
        painter.text(
            pos2(right, prect.bottom() + 8.0),
            Align2::RIGHT_TOP,
            &sub_text,
            font(12.0),
            if v.overdue { p.amber } else { p.muted },
        );
    }

    // 文字区
    let text_right = if variant.is_card() {
        prect.left() - 8.0
    } else {
        right - 160.0
    };
    let tw = (text_right - x0).max(60.0);
    let meta = v.title.clone();
    let sf = variant.step_font();
    let top = rect.top();
    match variant {
        Variant::MainBig => {
            let r = fit_text(
                &painter,
                pos2(x0, top + 24.0),
                Align2::LEFT_CENTER,
                &meta,
                font_bold(13.0),
                p.ink2,
                tw * 0.55,
            );
            let tag_text = format!("{} · 第 {}/{} 步", v.flow_name, v.step_no, v.step_total);
            let avail = (x0 + tw - r.right() - 10.0).max(0.0);
            if avail > 90.0 {
                tag(
                    &painter,
                    pos2(r.right() + 10.0, top + 24.0),
                    &tag_text,
                    11.0,
                    p.muted,
                    p.paper2,
                    false,
                );
            }
            fit_text(
                &painter,
                pos2(x0, top + 58.0),
                Align2::LEFT_CENTER,
                &v.step_name,
                font_bold(sf),
                p.ink,
                tw,
            );
            next_line(&painter, x0, top + 94.0, v, tw);
        }
        Variant::MainRow => {
            let r = fit_text(
                &painter,
                pos2(x0, top + 22.0),
                Align2::LEFT_CENTER,
                &v.step_name,
                font_bold(sf),
                p.ink,
                tw * 0.6,
            );
            let m = format!("{} · 第 {}/{} 步", v.title, v.step_no, v.step_total);
            fit_text(
                &painter,
                pos2(r.right() + 10.0, top + 23.0),
                Align2::LEFT_CENTER,
                &m,
                font(12.0),
                p.muted,
                (x0 + tw - r.right() - 10.0).max(0.0),
            );
            next_line(&painter, x0, top + 52.0, v, tw);
        }
        Variant::CardBig | Variant::CardRow => {
            let mut x = x0;
            let ptag = format!("P{}", v.priority);
            let (tfg, tbg) = if v.priority == 1 {
                (Color32::WHITE, p.accent)
            } else {
                (p.muted, p.paper)
            };
            x += tag(&painter, pos2(x, top + 24.0), &ptag, 11.0, tfg, tbg, true) + 8.0;
            fit_text(
                &painter,
                pos2(x, top + 24.0),
                Align2::LEFT_CENTER,
                &meta,
                font(11.5),
                p.muted,
                (x0 + tw - x).max(0.0),
            );
            let (sy, ny) = if variant == Variant::CardBig {
                (top + 56.0, top + 90.0)
            } else {
                (top + 52.0, top + 74.0)
            };
            let full = (right - x0).max(60.0);
            fit_text(
                &painter,
                pos2(x0, sy),
                Align2::LEFT_CENTER,
                &v.step_name,
                font_bold(sf),
                p.ink,
                full,
            );
            if variant == Variant::CardBig {
                next_line(&painter, x0, ny, v, full + 70.0);
            } else {
                next_line_small(&painter, x0, ny, v, full + 70.0);
            }
        }
    }
    let _ = (Id::NULL, fmt::duration(0));
    out
}

fn next_line(p: &egui::Painter, x: f32, y: f32, v: &TaskView, max_w: f32) {
    let c = pal();
    let mut x = x;
    let lbl = p.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        "下一步",
        font(12.5),
        c.muted,
    );
    x = lbl.right() + 8.0;
    match &v.next {
        Some((name, mins)) => {
            let r = fit_text(
                p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                name,
                font_bold(14.0),
                c.ink,
                (max_w - 70.0).max(40.0) * 0.6,
            );
            tag(
                p,
                pos2(r.right() + 8.0, y),
                &format!("给 {}", fmt::duration(*mins)),
                11.5,
                c.jade,
                c.jade_soft,
                true,
            );
        }
        None => {
            tag(p, pos2(x, y), "完成并归档", 11.5, c.jade, c.jade_soft, true);
        }
    }
}

fn next_line_small(p: &egui::Painter, x: f32, y: f32, v: &TaskView, max_w: f32) {
    let c = pal();
    let mut x = x;
    let lbl = p.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        "下一步",
        font(11.5),
        c.faint,
    );
    x = lbl.right() + 6.0;
    match &v.next {
        Some((name, mins)) => {
            let r = fit_text(
                p,
                pos2(x, y),
                Align2::LEFT_CENTER,
                name,
                font_bold(12.5),
                c.jade,
                (max_w - 60.0).max(40.0) * 0.6,
            );
            tag(
                p,
                pos2(r.right() + 6.0, y),
                &format!("给 {}", fmt::duration(*mins)),
                10.5,
                c.jade,
                c.jade_soft,
                true,
            );
        }
        None => {
            tag(p, pos2(x, y), "完成并归档", 10.5, c.jade, c.jade_soft, true);
        }
    }
}

/// 提醒行：圆圈 + 时间 + 标题 + 重复方式。
pub fn reminder_row(ui: &mut Ui, v: &crate::view::ReminderView, show_delete: bool) -> (bool, bool) {
    let p = pal();
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 46.0), Sense::hover());
    let key = ui.scope_id().with(("reminder", v.id));
    let bg = ui.interact(rect, key, Sense::hover());
    let hov = ui
        .ctx()
        .animate_bool_with_time(key.with("h"), bg.hovered(), 0.15);
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect,
        cr(12.0),
        lerp_color(p.card.gamma_multiply(0.7), p.card, hov),
    );
    painter.rect_stroke(
        rect,
        cr(12.0),
        Stroke::new(1.0, lerp_color(p.line, p.line_strong, hov)),
        StrokeKind::Inside,
    );
    let crect = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(26.0, 26.0));
    let cresp = ui.interact(crect, key.with("c"), Sense::click());
    paint_check_circle(ui, &cresp, crect, 26.0);
    let mut done = false;
    if cresp.clicked() {
        done = true;
    }
    cresp.on_hover_text("完成本次提醒");
    let tc = if v.passed { p.amber } else { p.ink };
    painter.text(
        pos2(rect.left() + 56.0, rect.center().y),
        Align2::LEFT_CENTER,
        &v.time_label,
        crate::theme::font_mono(14.0),
        tc,
    );
    let tx = rect.left()
        + 56.0
        + 8.0
        + text_width(&painter, &v.time_label, crate::theme::font_mono(14.0))
        + 14.0;
    let tag_w = text_width(&painter, v.repeat_label, font(11.5)) + 14.0;
    let mut right = rect.right() - 14.0;
    let mut del = false;
    if show_delete {
        let drect = Rect::from_center_size(pos2(right - 12.0, rect.center().y), vec2(24.0, 24.0));
        let dresp = ui.interact(drect, key.with("d"), Sense::click());
        if bg.hovered() || dresp.hovered() {
            let t = ui
                .ctx()
                .animate_bool_with_time(key.with("dh"), dresp.hovered(), 0.12);
            painter.rect_filled(drect, cr(8.0), with_alpha(p.accent_soft, t));
            draw_icon(
                &painter,
                Icon::Trash,
                drect.center(),
                14.0,
                lerp_color(p.faint, p.accent, t),
            );
        }
        if dresp.clicked() {
            del = true;
        }
        dresp.on_hover_text("删除提醒");
        right -= 32.0;
    }
    tag(
        &painter,
        pos2(right - tag_w, rect.center().y),
        v.repeat_label,
        11.5,
        p.jade,
        p.jade_soft,
        false,
    );
    fit_text(
        &painter,
        pos2(tx, rect.center().y),
        Align2::LEFT_CENTER,
        &v.title,
        font(15.0),
        p.ink,
        (right - tag_w - 10.0 - tx).max(40.0),
    );
    (done, del)
}
