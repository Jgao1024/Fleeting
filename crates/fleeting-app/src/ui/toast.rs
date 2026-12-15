//! 全局 toast：桌面底部居中的独立透明窗口，窗口最小化/关闭到托盘时同样可见。

use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::widgets::*;
use crate::state::{AppState, ToastKind};
use crate::theme::{font, font_bold, pal};

pub const TOAST_W: f32 = 440.0;
pub const TOAST_H: f32 = 76.0;
pub const TOAST_PAD: f32 = 14.0;

pub fn window_size() -> egui::Vec2 {
    vec2(TOAST_W + TOAST_PAD * 2.0, TOAST_H + TOAST_PAD * 2.0)
}

/// 返回 true 表示点击了「撤销」。
pub fn show_toast(ui: &mut Ui, state: &AppState) -> bool {
    let p = pal();
    let Some(t) = state.toast.as_ref() else {
        return false;
    };
    let ctx = ui.ctx().clone();
    ctx.request_repaint();
    let age = t.created.elapsed().as_secs_f32();
    let left = t.remaining();
    // 入场 350ms 弹簧感（轻微过冲），退场 220ms 下沉。
    let enter = {
        let x = (age / 0.35).clamp(0.0, 1.0);
        let c1 = 1.2;
        1.0 + (c1 + 1.0) * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
    };
    let leave = (left / 0.22).clamp(0.0, 1.0);
    let alpha = (age / 0.18).clamp(0.0, 1.0).min(leave);
    let dy = (1.0 - enter.min(1.12)) * 28.0 + (1.0 - leave) * 14.0;
    ui.set_opacity(alpha);

    let full = ui.max_rect();
    let rect = Rect::from_min_size(
        full.min + vec2(TOAST_PAD, TOAST_PAD + dy),
        vec2(TOAST_W, TOAST_H),
    );
    let pt = ui.painter().clone();
    let sh = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    pt.add(sh.as_shape(rect, cr(18.0)));
    pt.rect_filled(rect, cr(18.0), p.toast_bg);
    pt.rect_stroke(
        rect,
        cr(18.0),
        Stroke::new(1.0, with_alpha(p.toast_fg, 0.12)),
        StrokeKind::Inside,
    );

    // 左侧环形倒计时
    let c = pos2(rect.left() + 34.0, rect.center().y);
    let ring_col = match t.kind {
        ToastKind::Error => p.accent,
        ToastKind::Info => {
            if p.dark {
                p.jade_soft.gamma_multiply(1.0)
            } else {
                Color32::from_rgb(0x6f, 0xc4, 0xa8)
            }
        }
    };
    let ring_col = if p.dark && t.kind == ToastKind::Info {
        p.jade
    } else {
        ring_col
    };
    if t.undoable || t.kind == ToastKind::Error {
        let frac = left / t.ttl.as_secs_f32().max(0.1);
        draw_ring(&pt, c, 14.0, frac, with_alpha(p.toast_fg, 0.16), ring_col);
        pt.text(
            c,
            Align2::CENTER_CENTER,
            format!("{}", left.ceil() as i32),
            font_bold(12.0),
            p.toast_fg,
        );
    } else {
        pt.circle_filled(c, 14.0, with_alpha(ring_col, 0.22));
        draw_icon(&pt, Icon::Check, c, 14.0, ring_col);
    }

    // 文案
    let btn_w = if t.undoable { 84.0 } else { 0.0 };
    let tx = rect.left() + 62.0;
    let max_w = rect.right() - btn_w - 20.0 - tx;
    if t.detail.is_empty() {
        fit_text(
            &pt,
            pos2(tx, rect.center().y),
            Align2::LEFT_CENTER,
            &t.title,
            font_bold(14.0),
            p.toast_fg,
            max_w,
        );
    } else {
        fit_text(
            &pt,
            pos2(tx, rect.center().y - 11.0),
            Align2::LEFT_CENTER,
            &t.title,
            font_bold(14.0),
            p.toast_fg,
            max_w,
        );
        fit_text(
            &pt,
            pos2(tx, rect.center().y + 12.0),
            Align2::LEFT_CENTER,
            &t.detail,
            font(12.0),
            with_alpha(p.toast_fg, 0.7),
            max_w,
        );
    }

    // 撤销按钮
    let mut undo = false;
    if t.undoable {
        let br = Rect::from_center_size(
            pos2(rect.right() - 16.0 - 34.0, rect.center().y),
            vec2(72.0, 32.0),
        );
        let resp = ui.interact(br, Id::unique("toast-undo"), Sense::click());
        let h = ctx.animate_bool_with_time(Id::unique("toast-undo-h"), resp.hovered(), 0.12);
        let down = resp.is_pointer_button_down_on();
        let br = if down {
            Rect::from_center_size(br.center(), br.size() * 0.95)
        } else {
            br
        };
        pt.rect_filled(
            br,
            cr(10.0),
            lerp_color(
                with_alpha(p.toast_fg, 0.12),
                with_alpha(p.toast_fg, 0.24),
                h,
            ),
        );
        draw_icon(
            &pt,
            Icon::Undo,
            pos2(br.left() + 16.0, br.center().y),
            14.0,
            p.toast_fg,
        );
        pt.text(
            pos2(br.left() + 28.0, br.center().y),
            Align2::LEFT_CENTER,
            "撤销",
            font_bold(13.0),
            p.toast_fg,
        );
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            undo = true;
        }
    }
    undo
}
