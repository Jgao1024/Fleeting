//! 系统托盘：左键单击切换托盘卡片，右键菜单，图标角标随任务数更新。

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::brand;
use crate::events::{Bus, UiEvent};

pub struct Tray {
    icon: TrayIcon,
    item_card: MenuItem,
    last_count: usize,
    last_card_on: bool,
}

fn make_icon(count: usize) -> Result<Icon, String> {
    Icon::from_rgba(brand::render(32, count), 32, 32).map_err(|e| e.to_string())
}

fn tooltip(count: usize) -> String {
    if count == 0 {
        "Fleeting 流年 · 今天没有要推进的事项".to_string()
    } else {
        format!("Fleeting 流年 · 今天 {count} 件要推进")
    }
}

fn card_label(on: bool) -> &'static str {
    if on {
        "隐藏桌面待办卡片"
    } else {
        "显示桌面待办卡片"
    }
}

impl Tray {
    pub fn new(bus: &Bus, count: usize, card_on: bool) -> Result<Tray, String> {
        let menu = Menu::new();
        let item_open = MenuItem::new("打开主窗口", true, None);
        let item_card = MenuItem::new(card_label(card_on), true, None);
        let item_quit = MenuItem::new("退出 Fleeting", true, None);
        menu.append_items(&[
            &item_open,
            &item_card,
            &PredefinedMenuItem::separator(),
            &item_quit,
        ])
        .map_err(|e| e.to_string())?;

        let (open_id, card_id, quit_id) = (
            item_open.id().clone(),
            item_card.id().clone(),
            item_quit.id().clone(),
        );
        let b = bus.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if e.id == open_id {
                b.send(UiEvent::OpenToday);
            } else if e.id == card_id {
                b.send(UiEvent::ToggleDesktopCard);
            } else if e.id == quit_id {
                b.send(UiEvent::Quit);
            }
        })));
        let b = bus.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            // 只在左键「抬起」时切换一次，避免按下/抬起各触发一次。
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                b.send(UiEvent::TrayToggle);
            }
        }));

        let icon = TrayIconBuilder::new()
            .with_icon(make_icon(count)?)
            .with_tooltip(tooltip(count))
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Tray {
            icon,
            item_card,
            last_count: count,
            last_card_on: card_on,
        })
    }

    /// 任务数或卡片开关变化时更新图标角标、tooltip 与菜单文案。
    pub fn update(&mut self, count: usize, card_on: bool) {
        if count != self.last_count {
            match make_icon(count) {
                Ok(i) => {
                    let _ = self.icon.set_icon(Some(i));
                }
                Err(e) => tracing::warn!("生成托盘图标失败：{e}"),
            }
            let _ = self.icon.set_tooltip(Some(tooltip(count)));
            self.last_count = count;
        }
        if card_on != self.last_card_on {
            self.item_card.set_text(card_label(card_on));
            self.last_card_on = card_on;
        }
    }

    pub fn hide(&self) {
        let _ = self.icon.set_visible(false);
    }
}
