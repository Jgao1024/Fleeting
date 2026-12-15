//! 多窗口宿主。
//!
//! 根 viewport 是一个 1×1 的透明、不占任务栏的「宿主窗口」，永远存活并持续驱动 update；
//! 主窗口、桌面卡片、托盘卡片、全局 toast 都是它的子 viewport，由状态决定是否显示。
//! 这样「关闭主窗口到托盘」只是不再显示主窗口 viewport，卡片、调度与托盘不受影响。

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Rect, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
};
use fleeting_core::{DayPhase, WinGeom};

use crate::events::{Bus, UiEvent};
use crate::layout;
use crate::platform::{self, PxRect};
use crate::scheduler::Scheduler;
use crate::state::AppState;
use crate::theme;
use crate::tray::Tray;
use crate::ui::card_windows::{show_card, CardKind, CardWin};
use crate::ui::main_window::{show_main, MainUi};
use crate::ui::toast::{self, show_toast};

pub struct FleetingApp {
    state: AppState,
    rx: Receiver<UiEvent>,
    tray: Option<Tray>,
    scheduler: Scheduler,
    instance: Option<platform::InstanceGuard>,

    main_ui: MainUi,
    main_open: bool,
    main_builder: Option<ViewportBuilder>,
    main_focus_pending: bool,

    desktop: CardWin,
    desktop_builder: Option<ViewportBuilder>,
    desktop_applied: egui::Vec2,
    desktop_seen: Option<(egui::Pos2, Instant)>,
    desktop_level_topmost: bool,

    tray_card: CardWin,
    tray_open: bool,
    tray_builder: Option<ViewportBuilder>,
    tray_closed_at: Instant,
    tray_applied: egui::Vec2,
    tray_work: Rect,

    last_phase: Option<DayPhase>,
    quitting: bool,
    shot: crate::devshot::Shot,
}

const MAIN_ID: &str = "fleeting-main";
const DESKTOP_ID: &str = "fleeting-desktop-card";
const TRAY_ID: &str = "fleeting-tray-card";
const TOAST_ID: &str = "fleeting-toast";

impl FleetingApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut state: AppState,
        rx: Receiver<UiEvent>,
        bus: Bus,
        instance: Option<platform::InstanceGuard>,
        autostart_launch: bool,
        db_path: String,
    ) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::install_style(&cc.egui_ctx);
        bus.attach(cc.egui_ctx.clone());
        if let Some(g) = &instance {
            g.spawn_listener(bus.clone());
        }

        // 开机自启以注册表为准（安装程序也可能写入），让设置页与真实状态一致。
        #[cfg(windows)]
        {
            state.settings.autostart = platform::autostart_enabled();
        }

        // 启动即处理：到点/错过的提醒合并补发一次；当天首次打开生成简报。
        state.ensure_morning_brief();
        state.tick();

        let tray = match Tray::new(&bus, state.data.active_count(), state.settings.desktop_card) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::error!("创建托盘图标失败：{e}");
                None
            }
        };
        let scheduler = Scheduler::start(bus.clone(), Duration::from_secs(5));
        let main_open = !autostart_launch;
        tracing::info!("应用启动完成（autostart={autostart_launch}）");
        let dev = std::env::var("FLEETING_DEV").unwrap_or_default();
        let mut app = Self {
            state,
            rx,
            tray,
            scheduler,
            instance,
            main_ui: MainUi::new(db_path),
            main_open,
            main_builder: None,
            main_focus_pending: false,
            desktop: CardWin::new(CardKind::Desktop),
            desktop_builder: None,
            desktop_applied: egui::Vec2::ZERO,
            desktop_seen: None,
            desktop_level_topmost: true,
            tray_card: CardWin::new(CardKind::Tray),
            tray_open: false,
            tray_builder: None,
            tray_closed_at: Instant::now() - Duration::from_secs(10),
            tray_applied: egui::Vec2::ZERO,
            tray_work: Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1040.0)),
            last_phase: None,
            quitting: false,
            shot: crate::devshot::Shot::new(),
        };
        if dev.contains("tray") {
            app.tray_open = true;
            app.tray_card.reopen();
        }
        if dev.contains("toast") {
            if let Some(id) = app.state.data.active_tasks().first().map(|t| t.id) {
                app.state.advance(id);
            }
        }
        app
    }

    // ---------------------------------------------------------------- 几何

    fn work_areas(&self, ctx: &egui::Context) -> Vec<Rect> {
        let ppp = ctx.pixels_per_point().max(0.5);
        let px: Vec<PxRect> = platform::work_areas();
        if !px.is_empty() {
            return px
                .iter()
                .map(|r| {
                    Rect::from_min_max(
                        pos2(r.left as f32 / ppp, r.top as f32 / ppp),
                        pos2(r.right as f32 / ppp, r.bottom as f32 / ppp),
                    )
                })
                .collect();
        }
        // 非 Windows（开发环境）回退：用根视口报告的显示器尺寸，扣除菜单栏/任务栏估计值。
        let ms = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(vec2(1440.0, 900.0));
        vec![Rect::from_min_max(pos2(0.0, 32.0), pos2(ms.x, ms.y - 60.0))]
    }

    fn cursor_work(&self, ctx: &egui::Context) -> Rect {
        let areas = self.work_areas(ctx);
        let ppp = ctx.pixels_per_point().max(0.5);
        let p = platform::cursor_pos()
            .map(|(x, y)| pos2(x as f32 / ppp, y as f32 / ppp))
            .unwrap_or(areas[0].center());
        layout::pick_work_area(&areas, p, areas[0])
    }

    // ---------------------------------------------------------------- 事件

    fn open_main(&mut self, today: bool) {
        if today {
            self.main_ui.reset_to_today();
        }
        if !self.main_open {
            self.main_open = true;
            self.main_builder = None;
        } else {
            self.main_focus_pending = true;
        }
        self.close_tray_card();
    }

    fn close_tray_card(&mut self) {
        if self.tray_open {
            self.tray_open = false;
            self.tray_builder = None;
            self.tray_closed_at = Instant::now();
        }
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            if !matches!(ev, UiEvent::Tick) {
                tracing::info!("事件：{ev:?}");
            }
            match ev {
                UiEvent::Tick => {
                    self.state.tick();
                }
                UiEvent::OpenToday => self.open_main(true),
                UiEvent::OpenMain => self.open_main(false),
                UiEvent::TrayToggle => {
                    if self.tray_open {
                        self.close_tray_card();
                    } else if self.tray_closed_at.elapsed() > Duration::from_millis(350) {
                        // 若刚刚因点击托盘导致失焦收起，则这次点击视为「收起」，不再重新弹出。
                        self.tray_work = self.cursor_work(ctx);
                        self.tray_card.reopen();
                        self.tray_builder = None;
                        self.tray_open = true;
                    }
                }
                UiEvent::ToggleDesktopCard => {
                    let mut s = self.state.settings.clone();
                    s.desktop_card = !s.desktop_card;
                    self.state.apply_settings(s);
                }
                UiEvent::Quit => self.quit(ctx),
                UiEvent::SnoozeReminders(ids) => self.state.snooze_reminders(&ids),
                UiEvent::SnoozeBrief => {
                    self.state.snooze_brief();
                    self.state
                        .info_toast("稍后提醒", "10 分钟后再次提醒晨间简报");
                }
            }
        }
    }

    fn quit(&mut self, ctx: &egui::Context) {
        if self.quitting {
            return;
        }
        tracing::info!("正在退出：停止调度线程、隐藏托盘与窗口");
        self.quitting = true;
        self.scheduler.stop();
        if let Some(i) = &self.instance {
            i.stop();
        }
        if let Some(t) = &self.tray {
            t.hide();
        }
        self.state.save_settings();
        self.main_open = false;
        self.tray_open = false;
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    // ---------------------------------------------------------------- 窗口构造

    fn build_main(&self, ctx: &egui::Context, card_visible: bool) -> ViewportBuilder {
        let areas = self.work_areas(ctx);
        let primary = areas[0];
        let mut rect = match self.state.settings.main_window {
            Some(g) => {
                let size = vec2(g.w.max(layout::MAIN_MIN_W), g.h.max(layout::MAIN_MIN_H));
                let work = layout::pick_work_area(&areas, pos2(g.x + 40.0, g.y + 20.0), primary);
                let pos = layout::clamp_into(work, size, pos2(g.x, g.y));
                Rect::from_min_size(pos, size)
            }
            None => layout::initial_main_rect(primary, card_visible),
        };
        if card_visible {
            let work = layout::pick_work_area(&areas, rect.center(), primary);
            let cpos = self.card_pos(ctx);
            let card = layout::card_visible_rect(cpos, self.desktop.window_size());
            rect = layout::avoid_overlap(rect, card, work);
        }
        ViewportBuilder::default()
            .with_title("Fleeting 流年")
            .with_icon(crate::brand::egui_icon(64))
            .with_decorations(false)
            .with_inner_size(rect.size())
            .with_min_inner_size([layout::MAIN_MIN_W, layout::MAIN_MIN_H])
            .with_position(rect.min)
            .with_taskbar(true)
    }

    fn card_pos(&self, ctx: &egui::Context) -> egui::Pos2 {
        let areas = self.work_areas(ctx);
        let primary = areas[0];
        match self.state.settings.card_pos {
            Some((x, y)) => {
                let work = layout::pick_work_area(&areas, pos2(x + 40.0, y + 40.0), primary);
                layout::clamp_into(work, self.desktop.window_size(), pos2(x, y))
            }
            None => layout::default_card_pos(primary),
        }
    }

    fn build_desktop(&self, ctx: &egui::Context) -> ViewportBuilder {
        let topmost = self.state.settings.card_topmost;
        ViewportBuilder::default()
            .with_title("Fleeting 今日卡片")
            .with_decorations(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_window_level(if topmost {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_inner_size(self.desktop.window_size())
            .with_position(self.card_pos(ctx))
    }

    fn build_tray(&self) -> ViewportBuilder {
        let size = self.tray_card.window_size();
        ViewportBuilder::default()
            .with_title("Fleeting 托盘卡片")
            .with_decorations(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(size)
            .with_position(layout::tray_card_pos(self.tray_work, size))
    }

    fn build_toast(&self, ctx: &egui::Context) -> ViewportBuilder {
        let size = toast::window_size();
        let work = self.cursor_work(ctx);
        ViewportBuilder::default()
            .with_title("Fleeting 提示")
            .with_decorations(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(size)
            .with_position(layout::toast_pos(work, size) + vec2(0.0, toast::TOAST_PAD))
    }
}

impl eframe::App for FleetingApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.quitting {
            return;
        }
        // 宿主窗口不绘制任何内容。
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, egui::Color32::TRANSPARENT);

        // 配色：按本地时间自动切换（或固定），变化时更新全局 Visuals。
        let phase = self.state.phase();
        theme::set_palette(theme::Palette::of(phase));
        if self.last_phase != Some(phase) {
            theme::apply_visuals(&ctx, &theme::Palette::of(phase));
            self.last_phase = Some(phase);
            tracing::info!("配色切换为：{}", phase.label());
        }

        self.state.tick_ui();
        if let Some(t) = self.tray.as_mut() {
            t.update(
                self.state.data.active_count(),
                self.state.settings.desktop_card,
            );
        }
        ctx.request_repaint_after(Duration::from_secs(30));

        let main_maximized = self.main_open && self.main_ui.maximized;
        let want_desktop = self.state.settings.desktop_card && !main_maximized;

        // ---------------- 主窗口 ----------------
        if self.main_open {
            if self.main_builder.is_none() {
                self.main_builder = Some(self.build_main(&ctx, want_desktop));
            }
            let builder = self.main_builder.clone().unwrap_or_default();
            let id = ViewportId::from_hash_of(MAIN_ID);
            let mut close = false;
            let Self {
                state,
                main_ui,
                main_focus_pending,
                shot,
                ..
            } = self;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if *main_focus_pending {
                    *main_focus_pending = false;
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::Minimized(false));
                    ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
                }
                let out = show_main(ui, state, main_ui);
                shot.tick(ui, "main");
                if out.close || ui.input(|i| i.viewport().close_requested()) {
                    close = true;
                }
                // 持久化窗口位置与大小（最大化/最小化期间不记录）
                let minimized = ui.input(|i| i.viewport().minimized.unwrap_or(false));
                if !main_ui.maximized && !minimized {
                    let (outer, inner) =
                        ui.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
                    if let (Some(o), Some(inn)) = (outer, inner) {
                        if o.min.x > -10000.0 {
                            let g = WinGeom {
                                x: o.min.x,
                                y: o.min.y,
                                w: inn.width(),
                                h: inn.height(),
                            };
                            let changed = state.settings.main_window.is_none_or(|old| {
                                (old.x - g.x).abs() > 0.5
                                    || (old.y - g.y).abs() > 0.5
                                    || (old.w - g.w).abs() > 0.5
                                    || (old.h - g.h).abs() > 0.5
                            });
                            if changed {
                                state.settings.main_window = Some(g);
                                state.mark_settings_dirty();
                            }
                        }
                    }
                }
            });
            if close {
                self.state.save_settings();
                if self.state.settings.close_to_tray {
                    self.main_open = false;
                    self.main_builder = None;
                    self.main_ui.maximized = false;
                    self.state
                        .info_toast("已收起到托盘", "计时与提醒继续运行，点托盘图标查看今天");
                } else {
                    self.quit(&ctx);
                    return;
                }
            }
        }

        // ---------------- 桌面卡片 ----------------
        let want_desktop =
            self.state.settings.desktop_card && !(self.main_open && self.main_ui.maximized);
        if want_desktop {
            if self.desktop_builder.is_none() {
                self.desktop_builder = Some(self.build_desktop(&ctx));
                self.desktop_applied = self.desktop.window_size();
                self.desktop_level_topmost = self.state.settings.card_topmost;
                self.desktop.reopen();
            }
            let builder = self.desktop_builder.clone().unwrap_or_default();
            let id = ViewportId::from_hash_of(DESKTOP_ID);
            let max_list = 4.0 * 92.0 + 40.0;
            let mut unpin = false;
            let mut open_today = false;
            let Self {
                state,
                desktop,
                desktop_applied,
                desktop_seen,
                shot,
                ..
            } = self;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                let out = show_card(ui, state, desktop, max_list);
                shot.tick(ui, "desktop");
                unpin = out.close;
                open_today = out.open_today;
                // 内容高度变化 → 调整窗口大小
                let want = desktop.window_size();
                if (want - *desktop_applied).length() > 0.5 {
                    ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(want));
                    *desktop_applied = want;
                }
                // 拖动结束后（位置稳定 0.7 秒）记住位置
                if desktop.dragging {
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                    if let Some(o) = ui.input(|i| i.viewport().outer_rect) {
                        match *desktop_seen {
                            Some((pos, at)) if (pos - o.min).length() < 0.5 => {
                                if at.elapsed() > Duration::from_millis(700) {
                                    state.settings.card_pos = Some((o.min.x, o.min.y));
                                    state.mark_settings_dirty();
                                    desktop.dragging = false;
                                    *desktop_seen = None;
                                }
                            }
                            _ => *desktop_seen = Some((o.min, Instant::now())),
                        }
                    }
                }
            });
            // 置顶开关实时生效
            if self.desktop_level_topmost != self.state.settings.card_topmost {
                self.desktop_level_topmost = self.state.settings.card_topmost;
                let lvl = if self.desktop_level_topmost {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                };
                ctx.send_viewport_cmd_to(id, ViewportCommand::WindowLevel(lvl));
            }
            if unpin {
                let mut s = self.state.settings.clone();
                s.desktop_card = false;
                self.state.apply_settings(s);
            }
            if open_today {
                self.open_main(true);
            }
        } else {
            self.desktop_builder = None;
        }

        // ---------------- 托盘卡片 ----------------
        if self.tray_open {
            if self.tray_builder.is_none() {
                self.tray_builder = Some(self.build_tray());
                self.tray_applied = self.tray_card.window_size();
            }
            let builder = self.tray_builder.clone().unwrap_or_default();
            let id = ViewportId::from_hash_of(TRAY_ID);
            let work = self.tray_work;
            let max_list = (work.height() - 160.0).clamp(160.0, 4.0 * 92.0 + 40.0);
            let mut close = false;
            let mut open_today = false;
            let Self {
                state,
                tray_card,
                tray_applied,
                shot,
                ..
            } = self;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if !tray_card.focus_requested {
                    tray_card.focus_requested = true;
                    ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
                }
                let out = show_card(ui, state, tray_card, max_list);
                shot.tick(ui, "tray");
                close = out.close || out.escape || out.focus_lost;
                open_today = out.open_today;
                let want = tray_card.window_size();
                if (want - *tray_applied).length() > 0.5 {
                    *tray_applied = want;
                    ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(want));
                    ui.ctx().send_viewport_cmd(ViewportCommand::OuterPosition(
                        layout::tray_card_pos(work, want),
                    ));
                }
            });
            if open_today {
                self.open_main(true);
            } else if close {
                self.close_tray_card();
            }
        }

        // ---------------- 全局 toast ----------------
        if self.state.toast.is_some() {
            let builder = self.build_toast(&ctx);
            let id = ViewportId::from_hash_of(TOAST_ID);
            let mut undo = false;
            let Self { state, shot, .. } = self;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                undo = show_toast(ui, state);
                shot.tick(ui, "toast");
            });
            if undo {
                self.state.undo();
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.state.save_settings();
        self.scheduler.stop();
        tracing::info!("应用已退出");
    }
}
