//! 自绘控件：圆圈、胶囊、按钮、开关、输入框与矢量图标。

use eframe::egui::{
    self, epaint::PathStroke, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Id,
    Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::{self, font, font_bold, pal};

pub fn cr(r: f32) -> CornerRadius {
    CornerRadius::same(r.round().clamp(0.0, 255.0) as u8)
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    Color32::from_rgba_premultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

fn hover_t(ui: &Ui, resp: &Response) -> f32 {
    ui.ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.14)
}

fn pointer(ui: &Ui, resp: &Response) {
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

// ---------------------------------------------------------------- 图标

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Check,
    Plus,
    Close,
    Minimize,
    Maximize,
    Restore,
    Pin,
    Sliders,
    Up,
    Down,
    Trash,
    Clock,
    Sun,
    Bell,
    Edit,
    Undo,
}

/// 在 `c` 为中心、边长 `s` 的方框内绘制线性图标。
pub fn draw_icon(p: &Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let w = (s / 10.0).clamp(1.3, 2.2);
    let st = Stroke::new(w, color);
    let u = s / 2.0;
    let pt = |x: f32, y: f32| pos2(c.x + x * u, c.y + y * u);
    let line = |a: Pos2, b: Pos2| {
        p.line_segment([a, b], st);
    };
    let poly = |pts: &[Pos2]| {
        p.add(egui::Shape::line(pts.to_vec(), st));
    };
    match icon {
        Icon::Check => poly(&[pt(-0.62, 0.02), pt(-0.18, 0.46), pt(0.66, -0.42)]),
        Icon::Plus => {
            line(pt(-0.62, 0.0), pt(0.62, 0.0));
            line(pt(0.0, -0.62), pt(0.0, 0.62));
        }
        Icon::Close => {
            line(pt(-0.55, -0.55), pt(0.55, 0.55));
            line(pt(0.55, -0.55), pt(-0.55, 0.55));
        }
        Icon::Minimize => line(pt(-0.6, 0.0), pt(0.6, 0.0)),
        Icon::Maximize => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(s * 0.62)),
                cr(1.5),
                st,
                StrokeKind::Middle,
            );
        }
        Icon::Restore => {
            let q = s * 0.5;
            p.rect_stroke(
                Rect::from_min_size(pos2(c.x - u * 0.62, c.y - u * 0.34), Vec2::splat(q)),
                cr(1.5),
                st,
                StrokeKind::Middle,
            );
            poly(&[
                pt(-0.34, -0.34),
                pt(-0.34, -0.66),
                pt(0.62, -0.66),
                pt(0.62, 0.3),
                pt(0.3, 0.3),
            ]);
        }
        Icon::Pin => {
            // 图钉：斜置的钉帽 + 针
            poly(&[pt(-0.1, -0.72), pt(0.62, 0.0), pt(0.3, 0.32), pt(-0.2, 0.0)]);
            line(pt(-0.35, -0.38), pt(0.3, -0.72));
            line(pt(0.05, 0.2), pt(-0.62, 0.78));
        }
        Icon::Sliders => {
            line(pt(-0.75, -0.4), pt(0.75, -0.4));
            line(pt(-0.75, 0.4), pt(0.75, 0.4));
            p.circle(pt(0.25, -0.4), s * 0.12, pal().card, st);
            p.circle(pt(-0.25, 0.4), s * 0.12, pal().card, st);
        }
        Icon::Up => {
            line(pt(0.0, 0.6), pt(0.0, -0.6));
            poly(&[pt(-0.45, -0.15), pt(0.0, -0.62), pt(0.45, -0.15)]);
        }
        Icon::Down => {
            line(pt(0.0, -0.6), pt(0.0, 0.6));
            poly(&[pt(-0.45, 0.15), pt(0.0, 0.62), pt(0.45, 0.15)]);
        }
        Icon::Trash => {
            line(pt(-0.7, -0.5), pt(0.7, -0.5));
            line(pt(-0.25, -0.5), pt(-0.25, -0.75));
            line(pt(0.25, -0.5), pt(0.25, -0.75));
            line(pt(-0.25, -0.75), pt(0.25, -0.75));
            poly(&[
                pt(-0.5, -0.5),
                pt(-0.42, 0.78),
                pt(0.42, 0.78),
                pt(0.5, -0.5),
            ]);
        }
        Icon::Clock => {
            p.circle_stroke(c, u * 0.82, st);
            poly(&[pt(0.0, -0.45), pt(0.0, 0.0), pt(0.35, 0.22)]);
        }
        Icon::Sun => {
            p.circle_stroke(c, u * 0.34, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (sn, cs) = a.sin_cos();
                line(pt(cs * 0.62, sn * 0.62), pt(cs * 0.9, sn * 0.9));
            }
        }
        Icon::Bell => {
            poly(&[
                pt(-0.62, 0.45),
                pt(-0.45, 0.3),
                pt(-0.45, -0.2),
                pt(-0.2, -0.55),
                pt(0.2, -0.55),
                pt(0.45, -0.2),
                pt(0.45, 0.3),
                pt(0.62, 0.45),
                pt(-0.62, 0.45),
            ]);
            line(pt(-0.15, 0.72), pt(0.15, 0.72));
        }
        Icon::Edit => {
            poly(&[
                pt(-0.7, 0.7),
                pt(-0.62, 0.3),
                pt(0.3, -0.62),
                pt(0.7, -0.22),
                pt(-0.22, 0.7),
                pt(-0.7, 0.7),
            ]);
            line(pt(0.05, -0.37), pt(0.45, 0.03));
        }
        Icon::Undo => {
            poly(&[pt(-0.3, -0.6), pt(-0.7, -0.2), pt(-0.3, 0.2)]);
            poly(&[
                pt(-0.7, -0.2),
                pt(0.2, -0.2),
                pt(0.7, 0.1),
                pt(0.7, 0.5),
                pt(0.1, 0.6),
            ]);
        }
    }
}

// ---------------------------------------------------------------- 文字

/// 单行文字，超出宽度时以 … 截断。返回实际占用的宽度。
pub fn fit_text(
    p: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> Rect {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, max_w.max(8.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = p.layout_job(job);
    let rect = anchor.anchor_size(pos, galley.size());
    p.galley(rect.min, galley, color);
    rect
}

pub fn text_width(p: &Painter, text: &str, font: FontId) -> f32 {
    p.layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

/// 普通标签文字（占位布局用）。
pub fn label(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.label(egui::RichText::new(text).font(font(size)).color(color));
}
pub fn label_bold(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.label(egui::RichText::new(text).font(font_bold(size)).color(color));
}

// ---------------------------------------------------------------- 圆圈

/// 流转圆圈：悬停变玉绿并显示对勾，按下缩到 90%。
pub fn check_circle(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_check_circle(ui, &resp, rect, size);
    pointer(ui, &resp);
    resp.on_hover_text("完成当前步骤")
}

pub fn paint_check_circle(ui: &Ui, resp: &Response, rect: Rect, size: f32) {
    let t = hover_t(ui, resp);
    let down = resp.is_pointer_button_down_on();
    let scale = if down { 0.9 } else { 1.0 + 0.04 * t };
    let p = pal();
    let r = size / 2.0 * scale - 1.0;
    let c = rect.center();
    let fill = lerp_color(p.card, p.jade_soft, t);
    let stroke_c = lerp_color(p.line_strong, p.jade, t);
    let big = size > 36.0;
    let painter = ui.painter();
    painter.circle_filled(c, r, fill);
    painter.circle_stroke(c, r, Stroke::new(if big { 2.0 } else { 1.6 }, stroke_c));
    if t > 0.01 {
        draw_icon(
            painter,
            Icon::Check,
            c,
            size * 0.46 * scale,
            with_alpha(p.jade, t),
        );
    }
}

// ---------------------------------------------------------------- 按钮

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnStyle {
    Primary,
    Ghost,
    Danger,
    Soft,
}

pub fn button(ui: &mut Ui, text: &str, style: BtnStyle) -> Response {
    button_icon(ui, None, text, style)
}

pub fn button_icon(ui: &mut Ui, icon: Option<Icon>, text: &str, style: BtnStyle) -> Response {
    let p = pal();
    let f = font_bold(13.5);
    let tw = text_width(ui.painter(), text, f.clone());
    let iw = if icon.is_some() { 20.0 } else { 0.0 };
    let size = vec2(tw + iw + 28.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let t = hover_t(ui, &resp);
    let down = resp.is_pointer_button_down_on();
    let rect = if down {
        Rect::from_center_size(rect.center(), rect.size() * 0.97)
    } else {
        rect.translate(vec2(0.0, -t))
    };
    let (bg, fg, stroke) = match style {
        BtnStyle::Primary => (
            lerp_color(p.accent, p.accent_deep, t * 0.5),
            p.on_accent,
            Stroke::NONE,
        ),
        BtnStyle::Ghost => (
            lerp_color(p.card, p.paper2, t),
            p.ink,
            Stroke::new(1.0, lerp_color(p.line_strong, p.faint, t)),
        ),
        BtnStyle::Soft => (lerp_color(p.paper2, p.line, t), p.ink, Stroke::NONE),
        BtnStyle::Danger => (
            lerp_color(p.card, p.accent_soft, t),
            p.accent_deep,
            Stroke::new(1.0, lerp_color(p.line_strong, p.accent, t)),
        ),
    };
    let painter = ui.painter();
    if style == BtnStyle::Primary && t > 0.0 {
        let sh = egui::Shadow {
            offset: [0, 4],
            blur: 10,
            spread: 0,
            color: with_alpha(p.accent, 0.28 * t),
        };
        painter.add(sh.as_shape(rect, cr(10.0)));
    }
    painter.rect_filled(rect, cr(10.0), bg);
    if stroke.width > 0.0 {
        painter.rect_stroke(rect, cr(10.0), stroke, StrokeKind::Inside);
    }
    let mut x = rect.center().x - (tw + iw) / 2.0;
    if let Some(ic) = icon {
        draw_icon(painter, ic, pos2(x + 7.0, rect.center().y), 14.0, fg);
        x += iw;
    }
    painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, text, f, fg);
    pointer(ui, &resp);
    resp
}

/// 方形图标按钮（标题栏右侧图钉/设置等）。
pub fn icon_button(ui: &mut Ui, icon: Icon, active: bool, tip: &str) -> Response {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let t = hover_t(ui, &resp);
    let down = resp.is_pointer_button_down_on();
    let rect = if down {
        Rect::from_center_size(rect.center(), rect.size() * 0.94)
    } else {
        rect
    };
    let (bg, fg) = if active {
        (lerp_color(p.accent_soft, p.accent_soft, t), p.accent)
    } else {
        (
            lerp_color(Color32::TRANSPARENT, p.line, t),
            lerp_color(p.ink2, p.ink, t),
        )
    };
    ui.painter().rect_filled(rect, cr(10.0), bg);
    if active {
        ui.painter().rect_stroke(
            rect,
            cr(10.0),
            Stroke::new(1.0, with_alpha(p.accent, 0.5)),
            StrokeKind::Inside,
        );
    }
    draw_icon(ui.painter(), icon, rect.center(), 17.0, fg);
    pointer(ui, &resp);
    resp.on_hover_text(tip)
}

/// 胶囊：图标 + 文字。`clickable` 为 false 时只读（桌面卡片上的时间胶囊）。
pub fn pill(
    ui: &mut Ui,
    icon: Option<Icon>,
    text: &str,
    fg: Color32,
    bg: Color32,
    clickable: bool,
) -> Response {
    let f = font_bold(12.5);
    let tw = text_width(ui.painter(), text, f.clone());
    let iw = if icon.is_some() { 18.0 } else { 0.0 };
    let size = vec2(tw + iw + 22.0, 28.0);
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    paint_pill(ui, &resp, rect, icon, text, fg, bg, clickable);
    resp
}

#[allow(clippy::too_many_arguments)]
pub fn paint_pill(
    ui: &Ui,
    resp: &Response,
    rect: Rect,
    icon: Option<Icon>,
    text: &str,
    fg: Color32,
    bg: Color32,
    clickable: bool,
) {
    let p = pal();
    let t = if clickable { hover_t(ui, resp) } else { 0.0 };
    let down = clickable && resp.is_pointer_button_down_on();
    let rect = if down {
        Rect::from_center_size(rect.center(), rect.size() * 0.95)
    } else {
        rect
    };
    let f = font_bold(12.5);
    let tw = text_width(ui.painter(), text, f.clone());
    let iw = if icon.is_some() { 18.0 } else { 0.0 };
    let painter = ui.painter();
    painter.rect_filled(rect, cr(14.0), lerp_color(bg, p.line, t * 0.45));
    painter.rect_stroke(
        rect,
        cr(14.0),
        Stroke::new(1.0, with_alpha(fg, 0.22 + 0.2 * t)),
        StrokeKind::Inside,
    );
    let mut x = rect.center().x - (tw + iw) / 2.0;
    if let Some(ic) = icon {
        draw_icon(painter, ic, pos2(x + 7.0, rect.center().y), 13.0, fg);
        x += iw;
    }
    painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, text, f, fg);
    if clickable {
        pointer(ui, resp);
    }
}

/// 小标签（P1/第 2/4 步/给 1 天…）。返回占用宽度，不可交互。
pub fn tag(
    p: &Painter,
    left_center: Pos2,
    text: &str,
    size: f32,
    fg: Color32,
    bg: Color32,
    bold: bool,
) -> f32 {
    let f = if bold { font_bold(size) } else { font(size) };
    let tw = text_width(p, text, f.clone());
    let h = size + 8.0;
    let rect = Rect::from_min_size(
        pos2(left_center.x, left_center.y - h / 2.0),
        vec2(tw + 14.0, h),
    );
    p.rect_filled(rect, cr(h / 2.0), bg);
    p.text(rect.center(), Align2::CENTER_CENTER, text, f, fg);
    rect.width()
}

/// 分段/页签按钮。
pub fn tab_button(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let p = pal();
    let f = font_bold(14.0);
    let tw = text_width(ui.painter(), text, f.clone());
    let (rect, resp) = ui.allocate_exact_size(vec2(tw.max(32.0) + 36.0, 34.0), Sense::click());
    let t = hover_t(ui, &resp);
    let sel = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("sel"), selected, 0.18);
    let painter = ui.painter();
    if sel > 0.01 {
        let sh = egui::Shadow {
            offset: [0, 1],
            blur: 4,
            spread: 0,
            color: Color32::from_black_alpha((24.0 * sel) as u8),
        };
        painter.add(sh.as_shape(rect, cr(9.0)));
        painter.rect_filled(rect, cr(9.0), with_alpha(p.card, sel));
    } else if t > 0.01 {
        painter.rect_filled(rect, cr(9.0), with_alpha(p.line, 0.6 * t));
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        f,
        lerp_color(lerp_color(p.muted, p.ink, t), p.ink, sel),
    );
    pointer(ui, &resp);
    resp
}

/// 选项胶囊（设置里的配色、添加弹窗里的模式切换）。
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let p = pal();
    let f = font_bold(13.0);
    let tw = text_width(ui.painter(), text, f.clone());
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 28.0, 32.0), Sense::click());
    let t = hover_t(ui, &resp);
    let sel = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("sel"), selected, 0.16);
    let bg = lerp_color(lerp_color(p.card, p.paper2, t), p.ink, sel);
    let fg = lerp_color(p.ink2, p.card, sel);
    let painter = ui.painter();
    painter.rect_filled(rect, cr(16.0), bg);
    painter.rect_stroke(
        rect,
        cr(16.0),
        Stroke::new(1.0, lerp_color(p.line_strong, p.ink, sel)),
        StrokeKind::Inside,
    );
    painter.text(rect.center(), Align2::CENTER_CENTER, text, f, fg);
    pointer(ui, &resp);
    resp
}

/// 开关。
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = pal();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("on"), *on, 0.18);
    let painter = ui.painter();
    painter.rect_filled(rect, cr(12.0), lerp_color(p.line_strong, p.jade, t));
    let x = rect.left() + 12.0 + 18.0 * t;
    painter.circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    pointer(ui, &resp);
    resp
}

/// 带圆角边框与聚焦描边的单行输入框。
pub fn text_input(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    hint: &str,
    width: f32,
    size: f32,
) -> Response {
    let p = pal();
    let h = size + 20.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    // 背景必须先于文字绘制，否则会盖住输入内容。
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let f = ui
        .ctx()
        .animate_bool_with_time(id.with("focus"), focused, 0.14);
    ui.painter().rect_filled(rect, cr(10.0), p.card);
    ui.painter().rect_stroke(
        rect,
        cr(10.0),
        Stroke::new(1.0 + f, lerp_color(p.line_strong, p.jade, f)),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(12.0, 0.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.add_sized(
        inner.size(),
        egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(egui::RichText::new(hint).color(p.faint).font(font(size)))
            .font(font(size))
            .text_color(p.ink)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(egui::Align2::LEFT_CENTER),
    )
}

/// 绘制环形倒计时（toast 使用）：`frac` 为剩余比例 0..1。
pub fn draw_ring(p: &Painter, c: Pos2, r: f32, frac: f32, track: Color32, color: Color32) {
    p.circle_stroke(c, r, Stroke::new(2.5, track));
    let n = 40;
    let end = std::f32::consts::TAU * frac.clamp(0.0, 1.0);
    if end <= 0.01 {
        return;
    }
    let start = -std::f32::consts::FRAC_PI_2;
    let steps = ((n as f32) * frac).ceil().max(2.0) as usize;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + end * i as f32 / steps as f32;
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, PathStroke::new(2.5, color)));
}

pub fn separator_space(ui: &mut Ui, h: f32) {
    ui.add_space(h);
}

pub fn _unused(_: &theme::Palette) {}
