//! 主窗口：自绘标题栏、四页签（今天/全部/回顾/流程）、弹窗、设置抽屉。

use std::time::Instant;

use chrono::{Duration as ChronoDuration, Local, NaiveDate, NaiveTime, Timelike};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, Id, Key, Modifiers, Order, PointerButton, Rect,
    ResizeDirection, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand,
};
use fleeting_core::fmt;
use fleeting_core::ops::next_reminder_time;
use fleeting_core::schedule::{at_local, local_date};
use fleeting_core::{DayPhase, DoneKind, FlowDraft, Id as FId, Postpone, Repeat, Step, ThemeMode};

use super::cards::{reminder_row, task_card, Variant};
use super::widgets::*;
use crate::state::AppState;
use crate::theme::{font, font_bold, font_mono, pal};
use crate::view::{build_done, build_today};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Today,
    All,
    Review,
    Flows,
}

/// 「回顾」页的时间范围。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReviewRange {
    Today,
    Yesterday,
    Week,
    Month,
    All,
}

impl ReviewRange {
    const LIST: [ReviewRange; 5] = [
        ReviewRange::Today,
        ReviewRange::Yesterday,
        ReviewRange::Week,
        ReviewRange::Month,
        ReviewRange::All,
    ];
    fn label(self) -> &'static str {
        match self {
            ReviewRange::Today => "今天",
            ReviewRange::Yesterday => "昨天",
            ReviewRange::Week => "最近 7 天",
            ReviewRange::Month => "最近 30 天",
            ReviewRange::All => "全部",
        }
    }
    /// 范围的起始日期（含）。
    fn since(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            ReviewRange::Today => Some(today),
            ReviewRange::Yesterday => today.pred_opt(),
            ReviewRange::Week => Some(today - ChronoDuration::days(6)),
            ReviewRange::Month => Some(today - ChronoDuration::days(29)),
            ReviewRange::All => None,
        }
    }
    fn contains(self, day: NaiveDate, today: NaiveDate) -> bool {
        match self {
            ReviewRange::Yesterday => Some(day) == today.pred_opt(),
            _ => self.since(today).is_none_or(|s| day >= s),
        }
    }
}

/// 单次提醒的日期选项。
#[derive(Clone, Copy, PartialEq, Eq)]
enum RemDay {
    Today,
    Tomorrow,
    DayAfter,
}

impl RemDay {
    const LIST: [RemDay; 3] = [RemDay::Today, RemDay::Tomorrow, RemDay::DayAfter];
    fn label(self) -> &'static str {
        match self {
            RemDay::Today => "今天",
            RemDay::Tomorrow => "明天",
            RemDay::DayAfter => "后天",
        }
    }
    fn date(self, today: NaiveDate) -> NaiveDate {
        let n = match self {
            RemDay::Today => 0,
            RemDay::Tomorrow => 1,
            RemDay::DayAfter => 2,
        };
        today + ChronoDuration::days(n)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AddMode {
    Flow,
    Reminder,
}

struct AddForm {
    title: String,
    mode: AddMode,
    flow: Option<FId>,
    day: RemDay,
    hour: u32,
    minute: u32,
    repeat: Repeat,
    error: Option<String>,
    focus_title: bool,
}

impl AddForm {
    fn new() -> Self {
        // 提醒时间默认是 30 分钟后（向上取整到 5 分钟），日期默认今天，这样一打开就能直接添加。
        let now = Local::now() + ChronoDuration::minutes(30);
        let t = now + ChronoDuration::minutes(((5 - now.minute() % 5) % 5) as i64);
        let day = if t.date_naive() == Local::now().date_naive() {
            RemDay::Today
        } else {
            RemDay::Tomorrow
        };
        Self {
            title: String::new(),
            mode: AddMode::Flow,
            flow: None,
            day,
            hour: t.hour(),
            minute: t.minute(),
            repeat: Repeat::Once,
            error: None,
            focus_title: true,
        }
    }

    /// 把提醒时间设成「从现在起 minutes 分钟后」，并切到单次提醒。
    fn set_in_minutes(&mut self, minutes: i64) {
        let t = Local::now() + ChronoDuration::minutes(minutes);
        self.day = if t.date_naive() == Local::now().date_naive() {
            RemDay::Today
        } else {
            RemDay::Tomorrow
        };
        self.hour = t.hour();
        self.minute = t.minute();
        self.repeat = Repeat::Once;
        self.error = None;
    }
}

struct FlowForm {
    draft: FlowDraft,
    error: Option<String>,
    focus_name: bool,
}

enum Modal {
    Add(AddForm),
    Flow(FlowForm),
}

pub struct MainUi {
    pub tab: Tab,
    tab_changed: Instant,
    modal: Option<Modal>,
    modal_opened: Instant,
    drawer_open: bool,
    menu: Option<(FId, Rect)>,
    review_range: ReviewRange,
    pub maximized: bool,
    pub outer_rect: Option<Rect>,
    pub db_path: String,
}

#[derive(Default)]
pub struct MainOut {
    pub close: bool,
}

impl MainUi {
    pub fn new(db_path: String) -> Self {
        Self {
            tab: Tab::Today,
            tab_changed: Instant::now(),
            modal: None,
            modal_opened: Instant::now(),
            drawer_open: false,
            menu: None,
            review_range: ReviewRange::Week,
            maximized: false,
            outer_rect: None,
            db_path,
        }
    }

    pub fn goto(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.tab_changed = Instant::now();
        }
    }

    /// 回到「今天」并收起所有浮层（双击卡片 / 托盘「打开」使用）。
    pub fn reset_to_today(&mut self) {
        self.goto(Tab::Today);
        self.modal = None;
        self.menu = None;
        self.drawer_open = false;
    }

    pub fn open_drawer(&mut self) {
        self.drawer_open = true;
    }

    pub fn open_add(&mut self) {
        self.modal = Some(Modal::Add(AddForm::new()));
        self.modal_opened = Instant::now();
    }

    pub fn open_flow_editor(&mut self, draft: FlowDraft) {
        self.modal = Some(Modal::Flow(FlowForm {
            draft,
            error: None,
            focus_name: true,
        }));
        self.modal_opened = Instant::now();
    }
}

const TITLE_H: f32 = 40.0;
const TABS_H: f32 = 56.0;

pub fn show_main(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi) -> MainOut {
    let p = pal();
    let ctx = ui.ctx().clone();
    let mut out = MainOut::default();
    let full = ui.max_rect();
    mu.maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    mu.outer_rect = ctx.input(|i| i.viewport().outer_rect);

    ui.painter().rect_filled(full, 0.0, p.paper);

    // ---- 键盘：Esc 分层关闭；N / Ctrl+N 新建 ----
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        if mu.menu.is_some() {
            mu.menu = None;
        } else if mu.modal.is_some() {
            mu.modal = None;
        } else if mu.drawer_open {
            mu.drawer_open = false;
        }
    }
    let typing = ctx.egui_wants_keyboard_input();
    let new_key = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N))
        || (!typing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::N)));
    if new_key && mu.modal.is_none() {
        mu.open_add();
    }

    let title_rect = Rect::from_min_size(full.min, vec2(full.width(), TITLE_H));
    let tabs_rect = Rect::from_min_size(full.min + vec2(0.0, TITLE_H), vec2(full.width(), TABS_H));
    let body_rect = Rect::from_min_max(pos2(full.left(), tabs_rect.bottom()), full.max);

    // 页面与浮层先于标题栏按钮绘制，保证按钮在最上层。
    let body_blocked = mu.modal.is_some() || mu.drawer_open;
    draw_body(ui, state, mu, body_rect, body_blocked);
    draw_title_bar(ui, state, mu, title_rect, &mut out);
    draw_tabs(ui, state, mu, tabs_rect);
    draw_modal(ui, state, mu, full);
    draw_drawer(ui, state, mu, full);
    draw_task_menu(ui, state, mu);
    draw_db_error(ui, state, full);

    // 窗口边框与缩放抓手
    ui.painter().rect_stroke(
        full,
        0.0,
        Stroke::new(1.0, p.line_strong),
        StrokeKind::Inside,
    );
    if !mu.maximized {
        resize_grips(ui, full);
    }
    out
}

// ------------------------------------------------------------------ 标题栏

fn draw_title_bar(ui: &mut Ui, state: &AppState, mu: &mut MainUi, rect: Rect, out: &mut MainOut) {
    let p = pal();
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(rect, 0.0, p.paper2);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, p.line),
    );

    let drag = ui.interact(rect, Id::unique("titlebar"), Sense::click_and_drag());
    if drag.double_clicked_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!mu.maximized));
    } else if drag.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let pt = ui.painter().clone();
    let logo = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(22.0, 22.0));
    pt.rect_filled(logo, cr(6.0), p.jade);
    pt.text(
        logo.center() + vec2(0.0, 0.5),
        Align2::CENTER_CENTER,
        "流",
        font_bold(13.0),
        Color32::from_rgb(0xf7, 0xf3, 0xec),
    );
    let r = pt.text(
        pos2(logo.right() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Fleeting 流年",
        font_bold(14.0),
        p.ink,
    );
    pt.text(
        pos2(r.right() + 10.0, rect.center().y + 1.0),
        Align2::LEFT_CENTER,
        "销售流程待办",
        font(12.0),
        p.muted,
    );

    // 右侧窗口按钮
    let bw = 46.0;
    let names = [
        Icon::Minimize,
        if mu.maximized {
            Icon::Restore
        } else {
            Icon::Maximize
        },
        Icon::Close,
    ];
    let tips = [
        "最小化",
        if mu.maximized { "还原" } else { "最大化" },
        if state.settings.close_to_tray {
            "关闭到托盘"
        } else {
            "退出"
        },
    ];
    for (i, icon) in names.iter().enumerate() {
        let x = rect.right() - bw * (3 - i) as f32;
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(bw, TITLE_H - 1.0));
        let resp = ui.interact(r, Id::unique(("winbtn", i)), Sense::click());
        let h = ctx.animate_bool_with_time(Id::unique(("winbtn-h", i)), resp.hovered(), 0.12);
        let down = resp.is_pointer_button_down_on();
        let is_close = i == 2;
        let bg = if is_close {
            with_alpha(Color32::from_rgb(0xe8, 0x11, 0x23), h)
        } else {
            with_alpha(p.line, h)
        };
        pt.rect_filled(r, 0.0, bg);
        let fg = if is_close && h > 0.5 {
            Color32::WHITE
        } else {
            p.ink
        };
        let size = if down { 11.0 } else { 12.5 };
        draw_icon(&pt, *icon, r.center(), size, fg);
        resp.clone().on_hover_text(tips[i]);
        if resp.clicked() {
            match i {
                0 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!mu.maximized)),
                _ => out.close = true,
            }
        }
    }
    // 已保存到本机
    let sx = rect.right() - bw * 3.0 - 16.0;
    let t = pt.text(
        pos2(sx, rect.center().y),
        Align2::RIGHT_CENTER,
        "已保存到本机",
        font(12.0),
        p.muted,
    );
    pt.circle_filled(pos2(t.left() - 10.0, rect.center().y), 3.5, p.jade);
}

fn resize_grips(ui: &mut Ui, full: Rect) {
    let ctx = ui.ctx().clone();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let b = 5.0;
    let l = pos.x < full.left() + b;
    let r = pos.x > full.right() - b;
    let t = pos.y < full.top() + b;
    let bt = pos.y > full.bottom() - b;
    let dir = match (l, r, t, bt) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };
    if let Some((d, c)) = dir {
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

// ------------------------------------------------------------------ 页签栏

fn draw_tabs(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi, rect: Rect) {
    let p = pal();
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(24.0, 10.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
    // 页签容器
    let tabs = [
        (Tab::Today, "今天"),
        (Tab::All, "全部"),
        (Tab::Review, "回顾"),
        (Tab::Flows, "流程"),
    ];
    let (cont, _) =
        ui.allocate_exact_size(vec2(tabs.len() as f32 * 86.0 + 4.0, 38.0), Sense::hover());
    ui.painter().rect_filled(cont, cr(12.0), p.paper2);
    ui.painter()
        .rect_stroke(cont, cr(12.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
    let mut x = cont.left() + 4.0;
    for (tab, name) in tabs {
        let r = Rect::from_min_size(pos2(x, cont.top() + 2.0), vec2(82.0, 34.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(r));
        let resp = tab_button_fixed(&mut c, name, mu.tab == tab, r);
        if resp.clicked() {
            mu.goto(tab);
        }
        x += 86.0;
    }

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if button_icon(ui, Some(Icon::Plus), "新建", BtnStyle::Primary).clicked() {
            mu.open_add();
        }
        if icon_button(ui, Icon::Sliders, mu.drawer_open, "设置").clicked() {
            mu.drawer_open = !mu.drawer_open;
        }
        let pinned = state.settings.desktop_card;
        if icon_button(
            ui,
            Icon::Pin,
            pinned,
            if pinned {
                "取消桌面卡片"
            } else {
                "钉住今日卡片到桌面"
            },
        )
        .clicked()
        {
            let mut s = state.settings.clone();
            s.desktop_card = !s.desktop_card;
            state.apply_settings(s);
        }
    });
}

fn tab_button_fixed(ui: &mut Ui, text: &str, selected: bool, r: Rect) -> egui::Response {
    let p = pal();
    let resp = ui.interact(r, ui.scope_id().with(text), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.14);
    let sel = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("s"), selected, 0.18);
    let pt = ui.painter();
    if sel > 0.01 {
        let sh = egui::Shadow {
            offset: [0, 1],
            blur: 4,
            spread: 0,
            color: Color32::from_black_alpha((26.0 * sel) as u8),
        };
        pt.add(sh.as_shape(r, cr(9.0)));
        pt.rect_filled(r, cr(9.0), with_alpha(p.card, sel));
    } else if h > 0.01 {
        pt.rect_filled(r, cr(9.0), with_alpha(p.line, 0.6 * h));
    }
    pt.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        font_bold(14.5),
        lerp_color(lerp_color(p.muted, p.ink, h), p.ink, sel),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

// ------------------------------------------------------------------ 页面

fn draw_body(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi, body: Rect, blocked: bool) {
    let ctx = ui.ctx().clone();
    let fade = ease_out((mu.tab_changed.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0));
    if fade < 1.0 {
        ctx.request_repaint();
    }
    let col_w = (body.width() - 48.0).clamp(300.0, 780.0);
    let col = Rect::from_min_max(
        pos2(body.center().x - col_w / 2.0, body.top() + 4.0),
        pos2(body.center().x + col_w / 2.0, body.bottom()),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(col)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if blocked {
        // 弹窗/抽屉打开时不让底层控件响应。
        child.disable();
    }
    child.set_opacity(fade);
    child.add_space((1.0 - fade) * 8.0);
    match mu.tab {
        Tab::Today => page_today(&mut child, state, mu, col),
        Tab::All => page_all(&mut child, state, mu),
        Tab::Review => page_review(&mut child, state, mu),
        Tab::Flows => page_flows(&mut child, state, mu),
    }
}

fn page_title(ui: &mut Ui, title: &str, sub: &str) -> Rect {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let t = ui.painter().text(
        pos2(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        title,
        font_bold(30.0),
        p.ink,
    );
    if !sub.is_empty() {
        ui.painter().text(
            pos2(t.right() + 12.0, r.center().y + 5.0),
            Align2::LEFT_CENTER,
            sub,
            font(14.0),
            p.muted,
        );
    }
    r
}

fn section_header(ui: &mut Ui, title: &str, count: usize, hint: &str) {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let pt = ui.painter();
    let t = pt.text(
        pos2(r.left() + 2.0, r.center().y),
        Align2::LEFT_CENTER,
        title,
        font_bold(13.5),
        p.ink2,
    );
    let c = format!("{count}");
    let w = text_width(pt, &c, font_bold(11.5)) + 12.0;
    let cr_ = Rect::from_min_size(
        pos2(t.right() + 8.0, r.center().y - 9.0),
        vec2(w.max(20.0), 18.0),
    );
    pt.rect_filled(cr_, cr(9.0), p.line);
    pt.text(
        cr_.center(),
        Align2::CENTER_CENTER,
        c,
        font_bold(11.5),
        p.muted,
    );
    if !hint.is_empty() {
        pt.text(
            pos2(r.right() - 2.0, r.center().y),
            Align2::RIGHT_CENTER,
            hint,
            font(12.0),
            p.faint,
        );
    }
}

fn empty_card(ui: &mut Ui, title: &str, sub: &str) -> Rect {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
    let pt = ui.painter();
    pt.rect_filled(r, cr(16.0), with_alpha(p.card, 0.6));
    pt.rect_stroke(r, cr(16.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
    pt.text(
        r.center() - vec2(0.0, 26.0),
        Align2::CENTER_CENTER,
        title,
        font_bold(16.0),
        p.ink,
    );
    pt.text(
        r.center() - vec2(0.0, 4.0),
        Align2::CENTER_CENTER,
        sub,
        font(13.0),
        p.muted,
    );
    r
}

fn page_today(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi, col: Rect) {
    let p = pal();
    let today = build_today(state);
    let bar_h = 62.0;
    let list_h = (col.bottom() - ui.cursor().top() - bar_h - 8.0).max(120.0);

    egui::ScrollArea::vertical()
        .id_salt("today-scroll")
        .max_height(list_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
            // 标题 + 计数
            let r = page_title(ui, "今天", &fmt::date_with_weekday(today.date));
            let mut parts = vec![
                format!("{} 件要推进", today.tasks.len()),
                format!("{} 条提醒", today.reminders.len()),
            ];
            if today.overdue > 0 {
                parts.push(format!("{} 个已超时", today.overdue));
            }
            let mut x = r.right();
            for (i, s) in parts.iter().enumerate().rev() {
                let c = if i == 2 { p.accent } else { p.ink2 };
                let t = ui.painter().text(
                    pos2(x, r.center().y + 4.0),
                    Align2::RIGHT_CENTER,
                    s,
                    font_bold(13.0),
                    c,
                );
                x = t.left() - 14.0;
                if i > 0 {
                    ui.painter()
                        .circle_filled(pos2(x + 7.0, r.center().y + 4.0), 1.8, p.faint);
                }
            }

            // 晨间简报条
            if state.brief_visible() {
                let hour = chrono::Timelike::hour(&chrono::Local::now());
                let text = state.brief_now().banner(hour);
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
                let pt = ui.painter().clone();
                pt.rect_filled(r, cr(14.0), p.amber_soft);
                pt.rect_stroke(
                    r,
                    cr(14.0),
                    Stroke::new(1.0, with_alpha(p.amber, 0.3)),
                    StrokeKind::Inside,
                );
                let ic =
                    Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), vec2(28.0, 28.0));
                pt.circle_filled(ic.center(), 14.0, with_alpha(p.amber, 0.18));
                draw_icon(&pt, Icon::Sun, ic.center(), 16.0, p.amber);
                fit_text(
                    &pt,
                    pos2(r.left() + 50.0, r.center().y),
                    Align2::LEFT_CENTER,
                    &text,
                    font(13.5),
                    p.ink,
                    r.width() - 100.0,
                );
                let xr =
                    Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), vec2(28.0, 28.0));
                let resp = ui.interact(xr, Id::unique("brief-x"), Sense::click());
                let h =
                    ui.ctx()
                        .animate_bool_with_time(Id::unique("brief-x-h"), resp.hovered(), 0.12);
                pt.rect_filled(xr, cr(8.0), with_alpha(p.amber, 0.15 * h));
                draw_icon(&pt, Icon::Close, xr.center(), 12.0, p.muted);
                resp.clone().on_hover_text("收起，今天不再显示");
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    state.dismiss_brief();
                }
            }

            // 要推进的
            section_header(ui, "要推进的", today.tasks.len(), "点圆圈 = 完成当前步骤");
            if today.tasks.is_empty() {
                let r = empty_card(
                    ui,
                    "今天没有要推进的事项",
                    "新建一个流程任务，下一步和时限会自动排好",
                );
                let br = Rect::from_center_size(r.center() + vec2(0.0, 34.0), vec2(150.0, 34.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(br));
                let (label, to_flows) = if state.data.flows.is_empty() {
                    ("先创建一个流程", true)
                } else {
                    ("新建流程任务", false)
                };
                if button(&mut c, label, BtnStyle::Primary).clicked() {
                    if to_flows {
                        mu.goto(Tab::Flows);
                        mu.open_flow_editor(FlowDraft::blank());
                    } else {
                        mu.open_add();
                    }
                }
            }
            for (i, v) in today.tasks.iter().enumerate() {
                let variant = if i == 0 {
                    Variant::MainBig
                } else {
                    Variant::MainRow
                };
                let pulse = pulse_of(state, v.id);
                let o = task_card(ui, v, variant, pulse, 1.0);
                if pulse > 0.0 {
                    ui.ctx().request_repaint();
                }
                if o.advance {
                    state.advance(v.id);
                }
                if let Some(r) = o.pill {
                    mu.menu = Some((v.id, r));
                }
            }

            // 提醒
            ui.add_space(6.0);
            section_header(ui, "今天的提醒", today.reminders.len(), "到点会弹系统通知");
            if today.reminders.is_empty() {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                ui.painter().text(
                    r.left_center() + vec2(4.0, 0.0),
                    Align2::LEFT_CENTER,
                    "今天没有提醒。点下方「添加」，选「普通提醒」设置一个。",
                    font(13.0),
                    p.muted,
                );
            }
            for v in &today.reminders {
                let (done, del) = reminder_row(ui, v, true);
                if done {
                    state.complete_reminder(v.id);
                }
                if del {
                    state.delete_reminder(v.id);
                }
            }
            ui.add_space(8.0);
        });

    // 底部添加栏
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(Id::unique("addbar-h"), resp.hovered(), 0.14);
    let pt = ui.painter();
    pt.rect_filled(
        r,
        cr(14.0),
        lerp_color(p.card.gamma_multiply(0.8), p.card, h),
    );
    pt.rect_stroke(
        r,
        cr(14.0),
        Stroke::new(1.0, lerp_color(p.line_strong, p.accent, h * 0.6)),
        StrokeKind::Inside,
    );
    let ic = Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), vec2(24.0, 24.0));
    pt.rect_filled(ic, cr(7.0), lerp_color(p.line, p.accent_soft, h));
    draw_icon(
        pt,
        Icon::Plus,
        ic.center(),
        13.0,
        lerp_color(p.muted, p.accent, h),
    );
    pt.text(
        pos2(r.left() + 48.0, r.center().y),
        Align2::LEFT_CENTER,
        "添加任务或提醒，回车保存",
        font(14.0),
        lerp_color(p.muted, p.ink2, h),
    );
    key_caps(pt, pos2(r.right() - 14.0, r.center().y));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        mu.open_add();
    }
}

fn key_caps(pt: &egui::Painter, right_center: egui::Pos2) {
    let p = pal();
    let draw = |x_right: f32, s: &str, w: f32| -> f32 {
        let r = Rect::from_min_size(pos2(x_right - w, right_center.y - 10.0), vec2(w, 20.0));
        pt.rect_filled(r, cr(6.0), p.paper2);
        pt.rect_stroke(
            r,
            cr(6.0),
            Stroke::new(1.0, p.line_strong),
            StrokeKind::Inside,
        );
        pt.text(
            r.center(),
            Align2::CENTER_CENTER,
            s,
            font_mono(11.0),
            p.muted,
        );
        r.left()
    };
    let x = draw(right_center.x, "N", 22.0);
    pt.text(
        pos2(x - 6.0, right_center.y),
        Align2::RIGHT_CENTER,
        "+",
        font(11.0),
        p.faint,
    );
    draw(x - 16.0, "Ctrl", 38.0);
}

fn pulse_of(state: &AppState, id: FId) -> f32 {
    state
        .pulse
        .get(&id)
        .map(|at| 1.0 - (at.elapsed().as_secs_f32() / 0.9).clamp(0.0, 1.0))
        .unwrap_or(0.0)
}

fn page_all(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi) {
    let p = pal();
    let today = build_today(state);
    let done = build_done(state);
    egui::ScrollArea::vertical()
        .id_salt("all-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
            page_title(ui, "全部", "进行中与已完成的流程任务");
            section_header(ui, "进行中", today.tasks.len(), "按到期时间排序");
            if today.tasks.is_empty() {
                let r = empty_card(ui, "还没有进行中的任务", "新建一个流程任务开始推进");
                let br = Rect::from_center_size(r.center() + vec2(0.0, 34.0), vec2(130.0, 34.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(br));
                if button(&mut c, "新建任务", BtnStyle::Primary).clicked() {
                    mu.open_add();
                }
            }
            for v in &today.tasks {
                let pulse = pulse_of(state, v.id);
                let o = task_card(ui, v, Variant::MainRow, pulse, 1.0);
                if o.advance {
                    state.advance(v.id);
                }
                if let Some(r) = o.pill {
                    mu.menu = Some((v.id, r));
                }
            }
            ui.add_space(8.0);
            section_header(ui, "已完成", done.len(), "走完全部步骤的任务");
            if done.is_empty() {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                ui.painter().text(
                    r.left_center() + vec2(4.0, 0.0),
                    Align2::LEFT_CENTER,
                    "还没有已完成的任务。走完流程最后一步后会出现在这里。",
                    font(13.0),
                    p.muted,
                );
            }
            for d in &done {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
                let pt = ui.painter().clone();
                pt.rect_filled(r, cr(14.0), with_alpha(p.card, 0.7));
                pt.rect_stroke(r, cr(14.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
                let ic = pos2(r.left() + 30.0, r.center().y);
                pt.circle_filled(ic, 13.0, p.jade_soft);
                draw_icon(&pt, Icon::Check, ic, 14.0, p.jade);
                fit_text(
                    &pt,
                    pos2(r.left() + 58.0, r.center().y - 10.0),
                    Align2::LEFT_CENTER,
                    &d.title,
                    font_bold(15.5),
                    p.ink,
                    r.width() - 220.0,
                );
                let sub = format!(
                    "{} · 共 {} 步 · 完成于 {}",
                    d.flow_name, d.steps, d.completed_label
                );
                fit_text(
                    &pt,
                    pos2(r.left() + 58.0, r.center().y + 12.0),
                    Align2::LEFT_CENTER,
                    &sub,
                    font(12.0),
                    p.muted,
                    r.width() - 220.0,
                );
                let br =
                    Rect::from_center_size(pos2(r.right() - 56.0, r.center().y), vec2(88.0, 34.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(br));
                if button(&mut c, "恢复", BtnStyle::Ghost).clicked() {
                    state.restore(d.id);
                }
            }
            ui.add_space(16.0);
        });
}

fn page_review(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi) {
    let p = pal();
    let today = local_date(crate::state::now(), &Local);
    egui::ScrollArea::vertical()
        .id_salt("review-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
            let r = page_title(ui, "回顾", "每天完成了哪些事");
            // 时间范围下拉
            let br =
                Rect::from_center_size(pos2(r.right() - 70.0, r.center().y), vec2(140.0, 34.0));
            let mut c = ui.new_child(UiBuilder::new().max_rect(br));
            egui::ComboBox::from_id_salt("review-range")
                .width(132.0)
                .selected_text(mu.review_range.label())
                .show_ui(&mut c, |ui| {
                    for o in ReviewRange::LIST {
                        ui.selectable_value(&mut mu.review_range, o, o.label());
                    }
                });

            let range = mu.review_range;
            let mut days = state.data.done_by_day(&Local, range.since(today));
            days.retain(|(d, _)| range.contains(*d, today));
            let (mut tasks, mut steps, mut rems) = (0, 0, 0);
            for e in days.iter().flat_map(|(_, v)| v.iter()) {
                match e.kind {
                    DoneKind::Task => tasks += 1,
                    DoneKind::Step => steps += 1,
                    DoneKind::Reminder => rems += 1,
                }
            }
            if days.is_empty() {
                empty_card(
                    ui,
                    "这段时间还没有完成记录",
                    "点掉任务的圆圈或处理提醒后，会自动记在这里",
                );
            } else {
                let (sr, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                ui.painter().text(
                    sr.left_center() + vec2(2.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!(
                        "{} · 共 {} 天有记录 · 走完流程 {} 个 · 推进步骤 {} 次 · 处理提醒 {} 个",
                        range.label(),
                        days.len(),
                        tasks,
                        steps,
                        rems
                    ),
                    font(13.0),
                    p.muted,
                );
            }
            for (day, entries) in &days {
                ui.add_space(6.0);
                let name = if *day == today {
                    "今天".to_string()
                } else if Some(*day) == today.pred_opt() {
                    "昨天".to_string()
                } else {
                    String::new()
                };
                let head = if name.is_empty() {
                    fmt::date_with_weekday(*day)
                } else {
                    format!("{} · {}", name, fmt::date_with_weekday(*day))
                };
                section_header(ui, &head, entries.len(), "");
                for e in entries {
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
                    let pt = ui.painter().clone();
                    pt.rect_filled(r, cr(14.0), with_alpha(p.card, 0.8));
                    pt.rect_stroke(r, cr(14.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
                    pt.text(
                        pos2(r.left() + 16.0, r.center().y),
                        Align2::LEFT_CENTER,
                        fmt::hhmm(e.at, &Local),
                        font_mono(13.0),
                        p.muted,
                    );
                    let (bg, fg, tag) = match e.kind {
                        DoneKind::Task => (p.jade_soft, p.jade, "走完流程"),
                        DoneKind::Step => (p.line, p.muted, "推进一步"),
                        DoneKind::Reminder => (p.accent_soft, p.accent_deep, "提醒"),
                    };
                    let ic = pos2(r.left() + 84.0, r.center().y);
                    pt.circle_filled(ic, 12.0, bg);
                    draw_icon(&pt, Icon::Check, ic, 13.0, fg);
                    let tw = text_width(&pt, tag, font_bold(11.5)) + 18.0;
                    let tr = Rect::from_center_size(
                        pos2(r.right() - 16.0 - tw / 2.0, r.center().y),
                        vec2(tw, 22.0),
                    );
                    pt.rect_filled(tr, cr(11.0), bg);
                    pt.text(tr.center(), Align2::CENTER_CENTER, tag, font_bold(11.5), fg);
                    let max_w = r.width() - 120.0 - tw - 24.0;
                    let has_detail = !e.detail.is_empty();
                    fit_text(
                        &pt,
                        pos2(
                            r.left() + 108.0,
                            r.center().y - if has_detail { 9.0 } else { 0.0 },
                        ),
                        Align2::LEFT_CENTER,
                        &e.title,
                        font_bold(15.0),
                        p.ink,
                        max_w,
                    );
                    if has_detail {
                        fit_text(
                            &pt,
                            pos2(r.left() + 108.0, r.center().y + 11.0),
                            Align2::LEFT_CENTER,
                            &e.detail,
                            font(12.0),
                            p.muted,
                            max_w,
                        );
                    }
                }
            }
            ui.add_space(16.0);
        });
}

fn page_flows(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi) {
    let p = pal();
    egui::ScrollArea::vertical()
        .id_salt("flows-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 12.0);
            let r = page_title(ui, "流程", "步骤、先后与每步给多久，由你定义");
            let br =
                Rect::from_center_size(pos2(r.right() - 58.0, r.center().y), vec2(116.0, 34.0));
            let mut c = ui.new_child(UiBuilder::new().max_rect(br));
            if button_icon(&mut c, Some(Icon::Plus), "新建流程", BtnStyle::Primary).clicked() {
                mu.open_flow_editor(FlowDraft::blank());
            }
            if state.data.flows.is_empty() {
                let r = empty_card(
                    ui,
                    "还没有流程",
                    "比如「年度续约」：首次联系 → 确认需求 → 报价审批 → 签约",
                );
                let br = Rect::from_center_size(r.center() + vec2(0.0, 34.0), vec2(150.0, 34.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(br));
                if button(&mut c, "创建第一个流程", BtnStyle::Primary).clicked() {
                    mu.open_flow_editor(FlowDraft::blank());
                }
            }
            let flows = state.data.flows.clone();
            for f in &flows {
                let used = state.data.tasks_in_flow(f.id);
                let total: u32 = f.steps.iter().map(|s| s.minutes).sum();
                let w = ui.available_width();
                // 先量出步骤胶囊需要的行数
                let pt = ui.painter().clone();
                let mut rows = 1;
                let mut x = 0.0;
                let chip_texts: Vec<String> = f
                    .steps
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("{} {}  {}", i + 1, s.name, fmt::duration(s.minutes)))
                    .collect();
                for t in chip_texts.iter().map(|s| s.as_str()).chain(["完成"]) {
                    let cw = text_width(&pt, t, font(12.5)) + 26.0 + 16.0;
                    if x + cw > w - 40.0 && x > 0.0 {
                        rows += 1;
                        x = 0.0;
                    }
                    x += cw;
                }
                let h = 74.0 + rows as f32 * 34.0 + 10.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                pt.rect_filled(r, cr(16.0), p.card);
                pt.rect_stroke(r, cr(16.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
                let t = pt.text(
                    pos2(r.left() + 20.0, r.top() + 28.0),
                    Align2::LEFT_CENTER,
                    &f.name,
                    font_bold(18.0),
                    p.ink,
                );
                let meta = format!(
                    "{} 个任务在用 · 共 {} 步 · 总时长 {}",
                    used,
                    f.steps.len(),
                    fmt::duration(total)
                );
                pt.text(
                    pos2(t.right() + 14.0, r.top() + 30.0),
                    Align2::LEFT_CENTER,
                    meta,
                    font(12.5),
                    p.muted,
                );
                let er = Rect::from_center_size(
                    pos2(r.right() - 52.0, r.top() + 28.0),
                    vec2(76.0, 32.0),
                );
                let mut c = ui.new_child(UiBuilder::new().max_rect(er));
                if button_icon(&mut c, Some(Icon::Edit), "编辑", BtnStyle::Ghost).clicked() {
                    mu.open_flow_editor(FlowDraft::from_flow(f));
                }
                // 步骤胶囊序列
                let mut x = r.left() + 20.0;
                let mut y = r.top() + 74.0;
                let items: Vec<(String, bool)> = chip_texts
                    .iter()
                    .map(|s| (s.clone(), false))
                    .chain([("完成".to_string(), true)])
                    .collect();
                for (i, (txt, last)) in items.iter().enumerate() {
                    let cw = text_width(&pt, txt, font(12.5)) + 26.0;
                    if x + cw > r.right() - 20.0 && x > r.left() + 20.0 {
                        x = r.left() + 20.0;
                        y += 34.0;
                    }
                    let cr_ = Rect::from_min_size(pos2(x, y - 13.0), vec2(cw, 26.0));
                    let (bg, fg) = if *last {
                        (p.jade_soft, p.jade)
                    } else {
                        (p.paper2, p.ink2)
                    };
                    pt.rect_filled(cr_, cr(13.0), bg);
                    pt.rect_stroke(cr_, cr(13.0), Stroke::new(1.0, p.line), StrokeKind::Inside);
                    pt.text(cr_.center(), Align2::CENTER_CENTER, txt, font(12.5), fg);
                    x += cw + 4.0;
                    if i + 1 < items.len() {
                        pt.text(
                            pos2(x + 3.0, y),
                            Align2::LEFT_CENTER,
                            "→",
                            font(12.0),
                            p.faint,
                        );
                        x += 16.0;
                    }
                }
            }
            ui.add_space(16.0);
        });
}

// ------------------------------------------------------------------ 改期菜单

fn menu_item(ui: &mut Ui, icon: Icon, text: &str, danger: bool) -> egui::Response {
    let p = pal();
    let (r, resp) = ui.allocate_exact_size(vec2(224.0, 36.0), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let fg = if danger { p.accent_deep } else { p.ink };
    ui.painter().rect_filled(
        r,
        cr(8.0),
        with_alpha(if danger { p.accent_soft } else { p.line }, h),
    );
    draw_icon(
        ui.painter(),
        icon,
        pos2(r.left() + 20.0, r.center().y),
        15.0,
        fg,
    );
    ui.painter().text(
        pos2(r.left() + 40.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        font(13.5),
        fg,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn draw_task_menu(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi) {
    let Some((id, anchor)) = mu.menu else { return };
    let ctx = ui.ctx().clone();
    let pos = pos2(anchor.right() - 240.0, anchor.bottom() + 6.0);
    let mut chosen: Option<Result<Postpone, ()>> = None;
    let area = egui::Area::new(Id::unique("task-menu"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(&ctx, |ui| {
            egui::Frame::popup(ui.style())
                .fill(pal().card)
                .stroke(Stroke::new(1.0, pal().line_strong))
                .corner_radius(cr(12.0))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    if menu_item(ui, Icon::Clock, "延后 1 小时", false).clicked() {
                        chosen = Some(Ok(Postpone::OneHour));
                    }
                    if menu_item(ui, Icon::Sun, "改到明天 10:00", false).clicked() {
                        chosen = Some(Ok(Postpone::TomorrowTen));
                    }
                    if menu_item(ui, Icon::Undo, "按当前步骤重新计时", false).clicked() {
                        chosen = Some(Ok(Postpone::Restart));
                    }
                    ui.add_space(4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(224.0, 1.0), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, pal().line);
                    if menu_item(ui, Icon::Trash, "删除这个任务", true).clicked() {
                        chosen = Some(Err(()));
                    }
                });
        });
    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p));
    match chosen {
        Some(Ok(k)) => {
            state.postpone(id, k);
            mu.menu = None;
        }
        Some(Err(())) => {
            state.delete_task(id);
            mu.menu = None;
        }
        None if outside => mu.menu = None,
        None => {}
    }
}

// ------------------------------------------------------------------ 弹窗

fn modal_scrim(ui: &mut Ui, id: &str, rect: Rect, t: f32) -> egui::Response {
    ui.painter()
        .rect_filled(rect, 0.0, Color32::from_black_alpha((110.0 * t) as u8));
    ui.interact(rect, Id::unique(("scrim", id)), Sense::click_and_drag())
}

fn draw_modal(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi, full: Rect) {
    if mu.modal.is_none() {
        return;
    }
    let ctx = ui.ctx().clone();
    let t = ease_out((mu.modal_opened.elapsed().as_secs_f32() / 0.2).clamp(0.0, 1.0));
    if t < 1.0 {
        ctx.request_repaint();
    }
    let mut close = false;
    let mut modal = mu.modal.take();
    let mut goto_flows = false;
    egui::Area::new(Id::unique("modal-area"))
        .order(Order::Foreground)
        .fixed_pos(full.min)
        .interactable(true)
        .show(&ctx, |ui| {
            ui.set_clip_rect(full);
            // 遮罩不盖住标题栏，弹窗打开时仍可拖动窗口、最小化/关闭。
            let scrim_rect = Rect::from_min_max(full.min + vec2(0.0, TITLE_H), full.max);
            let scrim = modal_scrim(ui, "modal", scrim_rect, t);
            let base: f32 = match modal {
                Some(Modal::Add(_)) => 540.0,
                _ => 680.0,
            };
            let width = base.min(full.width() - 40.0);
            let top = full.top() + 90.0 - (1.0 - t) * -14.0;
            let area = Rect::from_min_size(
                pos2(full.center().x - width / 2.0, top),
                vec2(width, full.height() - 120.0),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(area)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_opacity(t);
            let bg_idx = child.painter().add(egui::Shape::Noop);
            let inner = child.scope_builder(UiBuilder::new().max_rect(area.shrink(24.0)), |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
                match modal.as_mut() {
                    Some(Modal::Add(f)) => {
                        if add_form_ui(ui, state, f, &mut goto_flows) {
                            close = true;
                        }
                    }
                    Some(Modal::Flow(f)) => {
                        if flow_form_ui(ui, state, f) {
                            close = true;
                        }
                    }
                    None => {}
                }
            });
            let card_rect = Rect::from_min_max(
                area.min,
                pos2(area.right(), inner.response.rect.bottom() + 24.0),
            );
            let sh = egui::Shadow {
                offset: [0, 14],
                blur: 36,
                spread: 0,
                color: Color32::from_black_alpha(70),
            };
            child.painter().set(
                bg_idx,
                egui::Shape::Vec(vec![
                    sh.as_shape(card_rect, cr(20.0)).into(),
                    egui::Shape::rect_filled(card_rect, cr(20.0), pal().card),
                    egui::Shape::rect_stroke(
                        card_rect,
                        cr(20.0),
                        Stroke::new(1.0, pal().line_strong),
                        StrokeKind::Inside,
                    ),
                ]),
            );
            // 点击遮罩关闭「添加」弹窗；流程编辑需要明确点取消，避免误丢内容。
            if scrim.clicked()
                && !card_rect.contains(scrim.interact_pointer_pos().unwrap_or_default())
            {
                if let Some(Modal::Add(_)) = modal {
                    close = true;
                }
            }
        });
    if goto_flows {
        mu.goto(Tab::Flows);
        mu.open_flow_editor(FlowDraft::blank());
    } else if !close {
        mu.modal = modal;
    }
}

fn modal_header(ui: &mut Ui, salt: &str, title: &str, sub: &str) -> bool {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    ui.painter().text(
        pos2(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        title,
        font_bold(20.0),
        p.ink,
    );
    if !sub.is_empty() {
        let w = text_width(ui.painter(), title, font_bold(20.0));
        ui.painter().text(
            pos2(r.left() + w + 12.0, r.center().y + 3.0),
            Align2::LEFT_CENTER,
            sub,
            font(12.5),
            p.muted,
        );
    }
    let xr = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(30.0, 30.0));
    let resp = ui.interact(xr, Id::unique(("hdr-x", salt)), Sense::click());
    let h = ui
        .ctx()
        .animate_bool_with_time(Id::unique(("hdr-x-h", salt)), resp.hovered(), 0.12);
    ui.painter().rect_filled(xr, cr(9.0), with_alpha(p.line, h));
    draw_icon(ui.painter(), Icon::Close, xr.center(), 14.0, p.muted);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn error_line(ui: &mut Ui, e: &Option<String>) {
    if let Some(e) = e {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
        ui.painter().text(
            r.left_center(),
            Align2::LEFT_CENTER,
            e,
            font(13.0),
            pal().accent_deep,
        );
    }
}

/// 返回 true 表示关闭弹窗。
fn add_form_ui(ui: &mut Ui, state: &mut AppState, f: &mut AddForm, goto_flows: &mut bool) -> bool {
    let p = pal();
    let mut close = false;
    if modal_header(ui, "add", "新建", "") {
        close = true;
    }
    let tid = Id::unique("add-title");
    let w = ui.available_width();
    let resp = text_input(
        ui,
        tid,
        &mut f.title,
        "要做什么？例如：恒远物流 · 车队管理系统",
        w,
        16.0,
    );
    if f.focus_title {
        resp.request_focus();
        f.focus_title = false;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if chip(ui, "按流程推进", f.mode == AddMode::Flow).clicked() {
            f.mode = AddMode::Flow;
            f.error = None;
        }
        if chip(ui, "普通提醒", f.mode == AddMode::Reminder).clicked() {
            f.mode = AddMode::Reminder;
            f.error = None;
        }
    });
    match f.mode {
        AddMode::Flow => {
            if state.data.flows.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(w, 74.0), Sense::hover());
                ui.painter().rect_filled(r, cr(12.0), p.paper2);
                ui.painter().text(
                    r.left_top() + vec2(16.0, 24.0),
                    Align2::LEFT_CENTER,
                    "还没有流程，先定义一个流程再新建任务。",
                    font(13.5),
                    p.ink2,
                );
                let br = Rect::from_min_size(r.left_top() + vec2(14.0, 38.0), vec2(120.0, 28.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(br));
                if button(&mut c, "去创建流程", BtnStyle::Soft).clicked() {
                    *goto_flows = true;
                }
            } else {
                if f.flow.is_none_or(|id| state.data.flow(id).is_none()) {
                    f.flow = state.data.flows.first().map(|x| x.id);
                }
                ui.label(
                    egui::RichText::new("选择流程")
                        .font(font_bold(12.5))
                        .color(p.muted),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let flows = state.data.flows.clone();
                    for fl in &flows {
                        if chip(ui, &fl.name, f.flow == Some(fl.id)).clicked() {
                            f.flow = Some(fl.id);
                        }
                    }
                });
                if let Some(fl) = f.flow.and_then(|id| state.data.flow(id)) {
                    let first = &fl.steps[0];
                    let (r, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
                    ui.painter().rect_filled(r, cr(12.0), p.jade_soft);
                    ui.painter().text(
                        r.left_top() + vec2(16.0, 18.0),
                        Align2::LEFT_CENTER,
                        format!(
                            "从第 1 步开始：{}（给 {}）",
                            first.name,
                            fmt::duration(first.minutes)
                        ),
                        font_bold(13.5),
                        p.jade,
                    );
                    ui.painter().text(
                        r.left_top() + vec2(16.0, 38.0),
                        Align2::LEFT_CENTER,
                        format!("后面还有 {} 步，会自动排好", fl.steps.len() - 1),
                        font(12.5),
                        p.ink2,
                    );
                }
            }
        }
        AddMode::Reminder => {
            let now = crate::state::now();
            let today = local_date(now, &Local);
            let label = |ui: &mut Ui, t: &str| {
                ui.label(egui::RichText::new(t).font(font_bold(12.5)).color(p.muted));
            };
            label(ui, "提醒方式");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                for r in Repeat::ALL {
                    if chip(ui, r.label(), f.repeat == r).clicked() {
                        f.repeat = r;
                        f.error = None;
                    }
                }
            });
            if f.repeat == Repeat::Once {
                label(ui, "哪一天");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    for d in RemDay::LIST {
                        if chip(ui, d.label(), f.day == d).clicked() {
                            f.day = d;
                            f.error = None;
                        }
                    }
                    ui.label(
                        egui::RichText::new(fmt::date_with_weekday(f.day.date(today)))
                            .font(font(12.5))
                            .color(p.muted),
                    );
                });
            }
            label(ui, "几点（点开选择）");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.spacing_mut().combo_height = 300.0;
                let hours: Vec<u32> = (0..24).collect();
                let mut minutes: Vec<u32> = (0..60).step_by(5).collect();
                if !minutes.contains(&f.minute) {
                    minutes.push(f.minute);
                    minutes.sort_unstable();
                }
                time_combo(ui, "add-hour", &mut f.hour, &hours, "时");
                time_combo(ui, "add-minute", &mut f.minute, &minutes, "分");
                ui.add_space(10.0);
                for (txt, m) in [("10 分钟后", 10), ("30 分钟后", 30), ("1 小时后", 60)] {
                    if chip(ui, txt, false).clicked() {
                        f.set_in_minutes(m);
                    }
                }
            });
            if let Some(t) = NaiveTime::from_hms_opt(f.hour, f.minute, 0) {
                let (text, ok) = if f.repeat == Repeat::Once {
                    let due = at_local(f.day.date(today), t, &Local);
                    if due <= now {
                        ("这个时间已经过了，请选之后的时间".to_string(), false)
                    } else {
                        (
                            format!("将在 {} 提醒", fmt::due_label(due, now, &Local)),
                            true,
                        )
                    }
                } else {
                    let next = next_reminder_time(t, f.repeat, now, &Local);
                    (
                        format!("下次提醒：{}", fmt::due_label(next, now, &Local)),
                        true,
                    )
                };
                ui.label(egui::RichText::new(text).font(font(13.0)).color(if ok {
                    p.jade
                } else {
                    p.accent_deep
                }));
            }
        }
    }
    error_line(ui, &f.error);
    ui.add_space(4.0);
    let mut submit = ui.input(|i| i.key_pressed(Key::Enter));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, "添加", BtnStyle::Primary).clicked() {
                submit = true;
            }
            if button(ui, "取消", BtnStyle::Ghost).clicked() {
                close = true;
            }
        });
    });
    if submit && !close {
        let res = match f.mode {
            AddMode::Flow => state.create_task(&f.title, f.flow),
            AddMode::Reminder => match NaiveTime::from_hms_opt(f.hour, f.minute, 0) {
                Some(t) if f.repeat == Repeat::Once => {
                    let today = local_date(crate::state::now(), &Local);
                    state.add_reminder_on(&f.title, f.day.date(today), t)
                }
                Some(t) => state.add_reminder(&f.title, t, f.repeat),
                None => Err(fleeting_core::CoreError::BadTime),
            },
        };
        match res {
            Ok(()) => close = true,
            Err(e) => f.error = Some(e.to_string()),
        }
    }
    close
}

/// 两位数的下拉选择（时 / 分）。
fn time_combo(ui: &mut Ui, salt: &str, value: &mut u32, opts: &[u32], unit: &str) {
    let mut v = *value;
    egui::ComboBox::from_id_salt(salt)
        .width(52.0)
        .selected_text(format!("{v:02}"))
        .show_ui(ui, |ui| {
            for o in opts {
                ui.selectable_value(&mut v, *o, format!("{o:02}"));
            }
        });
    *value = v;
    ui.label(
        egui::RichText::new(unit)
            .font(font(13.0))
            .color(pal().muted),
    );
}

const DURATIONS: [u32; 9] = [30, 60, 120, 240, 480, 1440, 2880, 4320, 10080];

#[allow(clippy::needless_range_loop)]
fn flow_form_ui(ui: &mut Ui, state: &mut AppState, f: &mut FlowForm) -> bool {
    let p = pal();
    let mut close = false;
    let editing = f.draft.id.is_some();
    if modal_header(
        ui,
        "flow",
        if editing {
            "编辑流程"
        } else {
            "新建流程"
        },
        "只影响之后新建的任务",
    ) {
        close = true;
    }
    let w = ui.available_width();
    let resp = text_input(
        ui,
        Id::unique("flow-name"),
        &mut f.draft.name,
        "流程名称，例如：年度续约流程",
        w,
        16.0,
    );
    if f.focus_name {
        resp.request_focus();
        f.focus_name = false;
    }
    ui.label(
        egui::RichText::new("步骤（上移 / 下移就是改「下一步」）")
            .font(font_bold(12.5))
            .color(p.muted),
    );
    let mut action: Option<(usize, i32)> = None;
    // 底部「添加一步」、错误提示和按钮行固定在可见区域内，步骤列表占用剩余高度并可滚动。
    let steps_h = (ui.available_height() - 140.0).clamp(96.0, 360.0);
    // 默认悬浮滚动条静止时完全透明，这里改用常显的细滚动条，让用户看得出可以滚动。
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        foreground_color: true,
        ..egui::style::ScrollStyle::thin()
    };
    egui::ScrollArea::vertical()
        .id_salt("flow-steps")
        .max_height(steps_h)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
            let n = f.draft.steps.len();
            for i in 0..n {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    let (r, _) = ui.allocate_exact_size(vec2(28.0, 40.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 12.0, p.line);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("{}", i + 1),
                        font_bold(12.5),
                        p.ink2,
                    );
                    let name_w = (ui.available_width() - 4.0 * 34.0 - 120.0 - 40.0).max(120.0);
                    text_input(
                        ui,
                        Id::unique(("step-name", i)),
                        &mut f.draft.steps[i].name,
                        "步骤名称",
                        name_w,
                        14.0,
                    );
                    let mut m = f.draft.steps[i].minutes;
                    egui::ComboBox::from_id_salt(("step-dur", i))
                        .width(104.0)
                        .selected_text(fmt::duration(m))
                        .show_ui(ui, |ui| {
                            let mut opts = DURATIONS.to_vec();
                            if !opts.contains(&m) {
                                opts.push(m);
                                opts.sort_unstable();
                            }
                            for o in opts {
                                ui.selectable_value(&mut m, o, fmt::duration(o));
                            }
                        });
                    f.draft.steps[i].minutes = m;
                    if i > 0 && icon_button(ui, Icon::Up, false, "上移").clicked() {
                        action = Some((i, -1));
                    } else if i == 0 {
                        ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    }
                    if i + 1 < n && icon_button(ui, Icon::Down, false, "下移").clicked() {
                        action = Some((i, 1));
                    } else if i + 1 >= n {
                        ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    }
                    if icon_button(ui, Icon::Trash, false, "删除这一步").clicked() {
                        action = Some((i, 0));
                    }
                });
            }
        });
    if let Some((i, d)) = action {
        match d {
            -1 => f.draft.steps.swap(i, i - 1),
            1 => f.draft.steps.swap(i, i + 1),
            _ => {
                f.draft.steps.remove(i);
            }
        }
        f.error = None;
    }
    ui.horizontal(|ui| {
        if button_icon(ui, Some(Icon::Plus), "添加一步", BtnStyle::Soft).clicked() {
            f.draft.steps.push(Step::new("", 1440));
        }
    });
    error_line(ui, &f.error);
    let mut save = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
        if editing && button(ui, "删除流程", BtnStyle::Danger).clicked() {
            if let Some(id) = f.draft.id {
                state.delete_flow(id);
                close = true;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, "保存", BtnStyle::Primary).clicked() {
                save = true;
            }
            if button(ui, "取消", BtnStyle::Ghost).clicked() {
                close = true;
            }
        });
    });
    if save {
        match state.save_flow(&f.draft) {
            Ok(()) => close = true,
            Err(e) => f.error = Some(e.to_string()),
        }
    }
    close
}

// ------------------------------------------------------------------ 设置抽屉

fn setting_row(ui: &mut Ui, title: &str, sub: &str, on: &mut bool) -> bool {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
    ui.painter().text(
        pos2(r.left(), r.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        font_bold(14.5),
        p.ink,
    );
    ui.painter().text(
        pos2(r.left(), r.center().y + 11.0),
        Align2::LEFT_CENTER,
        sub,
        font(12.0),
        p.muted,
    );
    let sr = Rect::from_center_size(pos2(r.right() - 21.0, r.center().y), vec2(42.0, 24.0));
    let mut c = ui.new_child(UiBuilder::new().max_rect(sr));
    switch(&mut c, on).changed()
}

fn draw_drawer(ui: &mut Ui, state: &mut AppState, mu: &mut MainUi, full: Rect) {
    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool_with_time(Id::unique("drawer-t"), mu.drawer_open, 0.26);
    if t <= 0.001 {
        return;
    }
    let k = ease_out(t);
    let p = pal();
    let width = 380.0f32.min(full.width() - 20.0);
    let mut close = false;
    let mut settings = state.settings.clone();
    let mut test_note = false;
    egui::Area::new(Id::unique("drawer-area"))
        .order(Order::Foreground)
        .fixed_pos(full.min)
        .show(&ctx, |ui| {
            ui.set_clip_rect(full);
            let scrim = modal_scrim(ui, "drawer", full, k);
            let x = full.right() - width * k;
            let rect = Rect::from_min_max(pos2(x, full.top()), pos2(x + width, full.bottom()));
            let sh = egui::Shadow {
                offset: [-6, 0],
                blur: 30,
                spread: 0,
                color: Color32::from_black_alpha(60),
            };
            ui.painter().add(sh.as_shape(rect, 0.0));
            ui.painter().rect_filled(rect, 0.0, p.paper2);
            ui.painter().line_segment(
                [rect.left_top(), rect.left_bottom()],
                Stroke::new(1.0, p.line_strong),
            );
            ui.interact(rect, Id::unique("drawer-block"), Sense::click_and_drag());
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(24.0, 20.0)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let ui = &mut child;
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            if modal_header(ui, "drawer", "设置", "") {
                close = true;
            }
            ui.add_space(6.0);
            setting_row(
                ui,
                "开机自启动",
                "登录 Windows 后在托盘静默启动",
                &mut settings.autostart,
            );
            setting_row(
                ui,
                "每日晨间简报",
                "每天第一次打开时汇总今日待办",
                &mut settings.morning_brief,
            );
            setting_row(
                ui,
                "系统通知",
                "提醒与简报到点弹出 Windows 通知",
                &mut settings.notifications,
            );
            setting_row(
                ui,
                "关闭窗口时留在系统托盘",
                "关闭后计时与提醒继续运行",
                &mut settings.close_to_tray,
            );
            setting_row(
                ui,
                "在桌面显示今日卡片",
                "与标题栏图钉、卡片上的「钉在桌面」同步",
                &mut settings.desktop_card,
            );
            setting_row(
                ui,
                "桌面卡片置顶",
                "关闭后卡片会被普通窗口盖住",
                &mut settings.card_topmost,
            );
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("配色")
                    .font(font_bold(14.5))
                    .color(p.ink),
            );
            ui.label(
                egui::RichText::new(format!(
                    "自动模式随时间切换：清晨 / 白天 / 黄昏 / 夜晚（现在是{}）",
                    state.phase().label()
                ))
                .font(font(12.0))
                .color(p.muted),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if chip(ui, "自动", settings.theme == ThemeMode::Auto).clicked() {
                    settings.theme = ThemeMode::Auto;
                }
                for ph in DayPhase::ALL {
                    if chip(ui, ph.label(), settings.theme == ThemeMode::Fixed(ph)).clicked() {
                        settings.theme = ThemeMode::Fixed(ph);
                    }
                }
            });
            ui.add_space(14.0);
            if button_icon(ui, Some(Icon::Bell), "发送测试通知", BtnStyle::Ghost).clicked() {
                test_note = true;
            }
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!("数据只保存在本机：\n{}", mu.db_path))
                    .font(font(11.5))
                    .color(p.faint),
            );
            ui.label(
                egui::RichText::new(format!("Fleeting 流年 v{}", env!("CARGO_PKG_VERSION")))
                    .font(font(11.5))
                    .color(p.faint),
            );

            if scrim.clicked() && !rect.contains(scrim.interact_pointer_pos().unwrap_or_default()) {
                close = true;
            }
        });
    if settings != state.settings {
        state.apply_settings(settings);
        ctx.request_repaint();
    }
    if test_note {
        let r = crate::platform::notify(
            &crate::platform::NoteKind::Brief,
            &format!("{} · 测试通知", crate::platform::APP_NAME),
            "如果你看到了这条通知，系统通知工作正常。",
            &state.bus,
        );
        match r {
            Ok(()) => state.info_toast("已发送测试通知", "稍等一两秒，在屏幕右下角查看"),
            Err(e) => state.error_toast(format!("通知发送失败：{e}")),
        }
    }
    if close {
        mu.drawer_open = false;
    }
}

fn draw_db_error(ui: &mut Ui, state: &mut AppState, full: Rect) {
    let Some(msg) = state.db_error.clone() else {
        return;
    };
    let p = pal();
    let r = Rect::from_min_size(
        pos2(full.left() + 24.0, full.bottom() - 52.0),
        vec2(full.width() - 48.0, 38.0),
    );
    egui::Area::new(Id::unique("db-error"))
        .order(Order::Tooltip)
        .fixed_pos(r.min)
        .show(ui.ctx(), |ui| {
            let (rr, _) = ui.allocate_exact_size(r.size(), Sense::hover());
            ui.painter().rect_filled(rr, cr(10.0), p.accent_soft);
            ui.painter()
                .rect_stroke(rr, cr(10.0), Stroke::new(1.0, p.accent), StrokeKind::Inside);
            fit_text(
                ui.painter(),
                rr.left_center() + vec2(14.0, 0.0),
                Align2::LEFT_CENTER,
                &format!("数据库提示：{msg}（详情见日志）"),
                font(13.0),
                p.accent_deep,
                rr.width() - 28.0,
            );
        });
}
