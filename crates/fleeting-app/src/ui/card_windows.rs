//! 桌面卡片与托盘卡片：两个独立透明 viewport，共用同一套内容绘制。

use std::time::Instant;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Id, Key, PointerButton, Rect, Sense, Stroke, StrokeKind, Ui,
    ViewportCommand,
};
use fleeting_core::fmt;
use fleeting_core::Id as TaskId;

use super::cards::{task_card, Variant};
use super::widgets::*;
use crate::layout::{CARD_PAD, DESKTOP_CARD_W, TRAY_CARD_W};
use crate::state::AppState;
use crate::theme::{font, font_bold, pal};
use crate::view::build_today;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Desktop,
    Tray,
}

pub struct CardWin {
    pub kind: CardKind,
    /// 内容高度（不含投影留白），由上一帧测量。
    pub content_h: f32,
    pub opened_at: Instant,
    last_p1: Option<TaskId>,
    p1_changed: Instant,
    /// 是否已经获得过焦点（托盘卡片只在「得到后又失去」时收起）。
    pub had_focus: bool,
    pub focus_requested: bool,
    /// 用户刚拖动过卡片，等位置稳定后再持久化。
    pub dragging: bool,
}

impl CardWin {
    pub fn new(kind: CardKind) -> Self {
        Self {
            kind,
            content_h: 260.0,
            opened_at: Instant::now(),
            last_p1: None,
            p1_changed: Instant::now() - std::time::Duration::from_secs(5),
            had_focus: false,
            focus_requested: false,
            dragging: false,
        }
    }

    pub fn reopen(&mut self) {
        self.opened_at = Instant::now();
        self.had_focus = false;
        self.focus_requested = false;
    }

    pub fn width(&self) -> f32 {
        match self.kind {
            CardKind::Desktop => DESKTOP_CARD_W,
            CardKind::Tray => TRAY_CARD_W,
        }
    }

    pub fn window_size(&self) -> egui::Vec2 {
        vec2(
            self.width() + CARD_PAD * 2.0,
            self.content_h + CARD_PAD * 2.0,
        )
    }
}

#[derive(Default)]
pub struct CardOut {
    pub open_today: bool,
    /// 桌面卡片：「钉在桌面」→ 取消卡片；托盘卡片：× → 收起
    pub close: bool,
    pub focus_lost: bool,
    pub escape: bool,
}

pub fn show_card(ui: &mut Ui, state: &mut AppState, win: &mut CardWin, max_list_h: f32) -> CardOut {
    let p = pal();
    let mut out = CardOut::default();
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();
    let card_w = win.width();

    // 入场动画：托盘卡片从右下角上浮，桌面卡片轻微上浮。
    let t = (win.opened_at.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
    let k = ease_out(t);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ui.set_opacity(k);
    let slide = (1.0 - k) * 10.0;

    let card_min = full.min + vec2(CARD_PAD, CARD_PAD + slide);
    let inner_min = card_min + vec2(14.0, 14.0);
    let inner_rect = Rect::from_min_size(inner_min, vec2(card_w - 28.0, 3000.0));

    // 背景占位：内容测量完后再回填圆角卡片。
    let bg_idx = ui.painter().add(egui::Shape::Noop);

    // 整张卡片的交互层：双击空白处打开主窗口；桌面卡片可拖动。
    let bg_rect = Rect::from_min_size(card_min, vec2(card_w, win.content_h));
    let bg = ui.interact(
        bg_rect,
        Id::unique(("card-bg", win.kind as u8)),
        Sense::click_and_drag(),
    );

    let today = build_today(state);
    // P1 变化时做入场动画
    let p1 = today.tasks.first().map(|t| t.id);
    if p1 != win.last_p1 {
        if win.last_p1.is_some() {
            win.p1_changed = Instant::now();
        }
        win.last_p1 = p1;
    }
    let p1_t = (win.p1_changed.elapsed().as_secs_f32() / 0.42).clamp(0.0, 1.0);
    if p1_t < 1.0 {
        ctx.request_repaint();
    }

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let cui = &mut child;
    cui.spacing_mut().item_spacing = vec2(0.0, 8.0);

    // ---- 头部 ----
    let head_h = 40.0;
    let (hrect, _) = cui.allocate_exact_size(vec2(card_w - 28.0, head_h), Sense::hover());
    {
        let pt = cui.painter().clone();
        let logo = Rect::from_min_size(hrect.min + vec2(0.0, 4.0), vec2(32.0, 32.0));
        pt.rect_filled(logo, cr(9.0), p.jade);
        pt.text(
            logo.center() + vec2(0.0, 0.5),
            Align2::CENTER_CENTER,
            "流",
            font_bold(17.0),
            Color32::from_rgb(0xf7, 0xf3, 0xec),
        );
        let r = pt.text(
            pos2(logo.right() + 10.0, hrect.center().y - 1.0),
            Align2::LEFT_CENTER,
            "今天",
            font_bold(21.0),
            p.ink,
        );
        pt.text(
            pos2(r.right() + 8.0, hrect.center().y + 3.0),
            Align2::LEFT_CENTER,
            fmt::date_with_weekday(today.date),
            font(12.0),
            p.muted,
        );
    }
    match win.kind {
        CardKind::Desktop => {
            let w = 92.0;
            let r = Rect::from_min_size(
                pos2(hrect.right() - w, hrect.center().y - 14.0),
                vec2(w, 28.0),
            );
            let resp = cui.interact(r, Id::unique("unpin"), Sense::click());
            paint_pill(
                cui,
                &resp,
                r,
                Some(Icon::Pin),
                "钉在桌面",
                p.jade,
                p.jade_soft,
                true,
            );
            resp.clone()
                .on_hover_text("取消桌面卡片（可在设置或主窗口图钉恢复）");
            if resp.clicked() {
                out.close = true;
            }
        }
        CardKind::Tray => {
            let r = Rect::from_center_size(
                pos2(hrect.right() - 14.0, hrect.center().y),
                vec2(30.0, 30.0),
            );
            let resp = cui.interact(r, Id::unique("tray-x"), Sense::click());
            let h = ctx.animate_bool_with_time(Id::unique("tray-x-h"), resp.hovered(), 0.12);
            cui.painter().rect_filled(r, cr(9.0), with_alpha(p.line, h));
            draw_icon(
                cui.painter(),
                Icon::Close,
                r.center(),
                14.0,
                lerp_color(p.muted, p.ink, h),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            resp.clone().on_hover_text("收起");
            if resp.clicked() {
                out.close = true;
            }
        }
    }

    // ---- 摘要 ----
    {
        let (r, _) = cui.allocate_exact_size(vec2(card_w - 28.0, 18.0), Sense::hover());
        let pt = cui.painter().clone();
        let mut s = format!("{} 件要推进", today.tasks.len());
        if today.overdue > 0 {
            s.push_str(&format!(" · {} 个已超时", today.overdue));
        }
        s.push_str(&format!(" · {} 条提醒", today.reminders.len()));
        let color = if today.overdue > 0 { p.amber } else { p.muted };
        pt.text(r.left_center(), Align2::LEFT_CENTER, s, font(12.0), color);
        let hint = if win.kind == CardKind::Desktop {
            "最急优先"
        } else {
            "按优先级排"
        };
        pt.text(
            r.right_center(),
            Align2::RIGHT_CENTER,
            hint,
            font_bold(11.5),
            p.accent,
        );
    }
    cui.add_space(2.0);

    // ---- 列表 ----
    if today.tasks.is_empty() {
        let (r, _) = cui.allocate_exact_size(vec2(card_w - 28.0, 110.0), Sense::hover());
        let pt = cui.painter().clone();
        pt.rect_filled(r, cr(14.0), with_alpha(p.paper, 0.6));
        pt.rect_stroke(r, cr(14.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
        pt.text(
            r.center() - vec2(0.0, 22.0),
            Align2::CENTER_CENTER,
            "今天没有要推进的事项",
            font_bold(15.0),
            p.ink,
        );
        pt.text(
            r.center() - vec2(0.0, 0.0),
            Align2::CENTER_CENTER,
            "在主窗口新建一个流程任务吧",
            font(12.0),
            p.muted,
        );
        let br = Rect::from_center_size(r.center() + vec2(0.0, 30.0), vec2(112.0, 28.0));
        let resp = cui.interact(br, Id::unique("open-empty"), Sense::click());
        paint_pill(
            cui,
            &resp,
            br,
            None,
            "打开主窗口",
            p.accent,
            p.accent_soft,
            true,
        );
        if resp.clicked() {
            out.open_today = true;
        }
    } else {
        egui::ScrollArea::vertical()
            .max_height(max_list_h)
            .auto_shrink([false, true])
            .show(cui, |lui| {
                lui.spacing_mut().item_spacing = vec2(0.0, 8.0);
                for (i, v) in today.tasks.iter().enumerate() {
                    let variant = if i == 0 {
                        Variant::CardBig
                    } else {
                        Variant::CardRow
                    };
                    let pulse = state
                        .pulse
                        .get(&v.id)
                        .map(|at| 1.0 - (at.elapsed().as_secs_f32() / 0.9).clamp(0.0, 1.0))
                        .unwrap_or(0.0);
                    let appear = if i == 0 { p1_t } else { 1.0 };
                    let o = task_card(lui, v, variant, pulse, appear);
                    if pulse > 0.0 {
                        ctx.request_repaint();
                    }
                    if o.advance {
                        state.advance(v.id);
                        ctx.request_repaint();
                    }
                }
            });
    }

    // ---- 页脚 ----
    {
        let (r, _) = cui.allocate_exact_size(vec2(card_w - 28.0, 22.0), Sense::hover());
        let pt = cui.painter();
        pt.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, p.line));
        pt.text(
            r.left_center() + vec2(0.0, 3.0),
            Align2::LEFT_CENTER,
            "点圆圈完成当前步骤",
            font(11.0),
            p.faint,
        );
        pt.text(
            r.right_center() + vec2(0.0, 3.0),
            Align2::RIGHT_CENTER,
            "双击空白处打开主窗口",
            font(11.0),
            p.faint,
        );
    }

    let used = cui.min_rect().height() + 14.0 + 8.0;
    if (used - win.content_h).abs() > 0.5 {
        win.content_h = used;
        ctx.request_repaint();
    }

    // 回填卡片背景（毛玻璃 + 投影）
    let card_rect = Rect::from_min_size(card_min, vec2(card_w, used));
    let sh = egui::Shadow {
        offset: [0, 6],
        blur: 22,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 120 } else { 54 }),
    };
    let mut shapes = vec![sh.as_shape(card_rect, cr(18.0)).into()];
    shapes.push(egui::Shape::rect_filled(card_rect, cr(18.0), p.glass));
    shapes.push(egui::Shape::rect_stroke(
        card_rect,
        cr(18.0),
        Stroke::new(1.0, with_alpha(p.line_strong, 0.9)),
        StrokeKind::Inside,
    ));
    ui.painter().set(bg_idx, egui::Shape::Vec(shapes));

    // 手势：双击非按钮区域 → 打开主窗口（按钮在上层先消费了自己的点击）。
    if bg.double_clicked_by(PointerButton::Primary) {
        out.open_today = true;
    }
    if win.kind == CardKind::Desktop && bg.drag_started_by(PointerButton::Primary) {
        win.dragging = true;
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    // 焦点与 Esc（托盘卡片使用）
    let (focused, esc) = ctx.input(|i| (i.viewport().focused, i.key_pressed(Key::Escape)));
    if let Some(f) = focused {
        if f {
            win.had_focus = true;
        } else if win.had_focus {
            out.focus_lost = true;
        }
    }
    out.escape = esc;
    out
}
