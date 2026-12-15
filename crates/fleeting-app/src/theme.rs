//! 配色（四个时段）、字体与全局样式。

use std::cell::Cell;
use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use fleeting_core::DayPhase;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub phase: DayPhase,
    pub dark: bool,
    pub ink: Color32,
    pub ink2: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub paper: Color32,
    pub paper2: Color32,
    pub card: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub accent: Color32,
    pub accent_deep: Color32,
    pub accent_soft: Color32,
    pub jade: Color32,
    pub jade_soft: Color32,
    pub amber: Color32,
    pub amber_soft: Color32,
    /// 桌面/托盘卡片的毛玻璃底色（带透明度）。
    pub glass: Color32,
    /// toast 底色与文字。
    pub toast_bg: Color32,
    pub toast_fg: Color32,
    /// 主按钮上的文字色。
    pub on_accent: Color32,
}

impl Palette {
    pub fn of(phase: DayPhase) -> Palette {
        match phase {
            // 白天：设计稿原配色。
            DayPhase::Day => Palette {
                phase,
                dark: false,
                ink: rgb(0x1f, 0x2a, 0x28),
                ink2: rgb(0x37, 0x43, 0x3f),
                muted: rgb(0x7b, 0x7a, 0x70),
                faint: rgb(0xa7, 0xa2, 0x96),
                paper: rgb(0xf7, 0xf3, 0xec),
                paper2: rgb(0xfb, 0xf8, 0xf3),
                card: rgb(0xff, 0xfd, 0xf9),
                line: rgb(0xe7, 0xdf, 0xd2),
                line_strong: rgb(0xd8, 0xce, 0xbd),
                accent: rgb(0xe6, 0x58, 0x2f),
                accent_deep: rgb(0xb9, 0x43, 0x20),
                accent_soft: rgb(0xfb, 0xe9, 0xe1),
                jade: rgb(0x2f, 0x6c, 0x5d),
                jade_soft: rgb(0xe4, 0xef, 0xe9),
                amber: rgb(0xa6, 0x6a, 0x14),
                amber_soft: rgb(0xf8, 0xec, 0xd8),
                glass: Color32::from_rgba_unmultiplied(0xfb, 0xf8, 0xf3, 0xf0),
                toast_bg: rgb(0x1f, 0x2a, 0x28),
                toast_fg: rgb(0xf7, 0xf3, 0xec),
                on_accent: rgb(0xff, 0xff, 0xff),
            },
            // 清晨：薄雾鼠尾草绿，珊瑚色点缀。
            DayPhase::Dawn => Palette {
                phase,
                dark: false,
                ink: rgb(0x1d, 0x2c, 0x2e),
                ink2: rgb(0x35, 0x48, 0x4a),
                muted: rgb(0x71, 0x80, 0x7b),
                faint: rgb(0xa2, 0xaf, 0xa8),
                paper: rgb(0xee, 0xf3, 0xee),
                paper2: rgb(0xf5, 0xf9, 0xf5),
                card: rgb(0xfc, 0xfe, 0xfb),
                line: rgb(0xd9, 0xe3, 0xdb),
                line_strong: rgb(0xc3, 0xd1, 0xc7),
                accent: rgb(0xef, 0x6f, 0x4a),
                accent_deep: rgb(0xbf, 0x4c, 0x2b),
                accent_soft: rgb(0xfc, 0xe9, 0xe0),
                jade: rgb(0x2f, 0x7a, 0x6b),
                jade_soft: rgb(0xdc, 0xee, 0xe7),
                amber: rgb(0x9c, 0x66, 0x16),
                amber_soft: rgb(0xf7, 0xeb, 0xd3),
                glass: Color32::from_rgba_unmultiplied(0xf5, 0xf9, 0xf5, 0xf0),
                toast_bg: rgb(0x1d, 0x2c, 0x2e),
                toast_fg: rgb(0xee, 0xf3, 0xee),
                on_accent: rgb(0xff, 0xff, 0xff),
            },
            // 黄昏：暖杏色与酒红棕。
            DayPhase::Dusk => Palette {
                phase,
                dark: false,
                ink: rgb(0x33, 0x25, 0x22),
                ink2: rgb(0x4d, 0x3a, 0x35),
                muted: rgb(0x8a, 0x73, 0x69),
                faint: rgb(0xb8, 0xa3, 0x97),
                paper: rgb(0xf6, 0xe8, 0xdd),
                paper2: rgb(0xfa, 0xef, 0xe6),
                card: rgb(0xff, 0xf8, 0xf2),
                line: rgb(0xea, 0xd3, 0xc3),
                line_strong: rgb(0xdb, 0xbd, 0xa8),
                accent: rgb(0xd8, 0x45, 0x2a),
                accent_deep: rgb(0xa8, 0x32, 0x1c),
                accent_soft: rgb(0xfb, 0xdf, 0xd3),
                jade: rgb(0x3b, 0x6a, 0x5c),
                jade_soft: rgb(0xe3, 0xea, 0xdd),
                amber: rgb(0xa8, 0x5a, 0x10),
                amber_soft: rgb(0xf8, 0xe3, 0xc6),
                glass: Color32::from_rgba_unmultiplied(0xfa, 0xef, 0xe6, 0xf0),
                toast_bg: rgb(0x33, 0x25, 0x22),
                toast_fg: rgb(0xf6, 0xe8, 0xdd),
                on_accent: rgb(0xff, 0xff, 0xff),
            },
            // 夜晚：墨绿近黑，文字为暖纸色。
            DayPhase::Night => Palette {
                phase,
                dark: true,
                ink: rgb(0xee, 0xe7, 0xdb),
                ink2: rgb(0xd0, 0xc9, 0xbc),
                muted: rgb(0x98, 0x9b, 0x92),
                faint: rgb(0x6c, 0x72, 0x6d),
                paper: rgb(0x14, 0x1b, 0x1a),
                paper2: rgb(0x1a, 0x23, 0x22),
                card: rgb(0x21, 0x2c, 0x2a),
                line: rgb(0x2e, 0x3a, 0x38),
                line_strong: rgb(0x3d, 0x4b, 0x48),
                accent: rgb(0xf0, 0x6a, 0x3e),
                accent_deep: rgb(0xff, 0x8a, 0x5f),
                accent_soft: rgb(0x3b, 0x28, 0x21),
                jade: rgb(0x62, 0xb8, 0x9f),
                jade_soft: rgb(0x1e, 0x3a, 0x33),
                amber: rgb(0xe3, 0xa5, 0x4f),
                amber_soft: rgb(0x3a, 0x2e, 0x18),
                glass: Color32::from_rgba_unmultiplied(0x1a, 0x23, 0x22, 0xf0),
                toast_bg: rgb(0xee, 0xe7, 0xdb),
                toast_fg: rgb(0x14, 0x1b, 0x1a),
                on_accent: rgb(0xff, 0xff, 0xff),
            },
        }
    }
}

thread_local! {
    static CURRENT: Cell<Palette> = Cell::new(Palette::of(DayPhase::Day));
}

/// 当前配色。UI 线程内每帧开头由 `apply` 设置。
pub fn pal() -> Palette {
    CURRENT.with(|c| c.get())
}

pub fn set_palette(p: Palette) {
    CURRENT.with(|c| c.set(p));
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold())
}
pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "noto-regular".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansSC-Regular-subset.ttf"
        ))),
    );
    fonts.font_data.insert(
        "noto-bold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansSC-Bold-subset.ttf"
        ))),
    );
    // 比例字体：Noto 在前（含 ASCII 与中文），egui 默认字体作为符号兜底。
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "noto-regular".into());
    // 等宽字体：数字用 egui 默认等宽，中文回退到 Noto。
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("noto-regular".into());
    fonts
        .families
        .insert(bold(), vec!["noto-bold".into(), "noto-regular".into()]);
    ctx.set_fonts(fonts);
}

/// 把当前配色应用到 egui 的 Visuals（用于文本输入、滚动条等内置控件）。
pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(p.ink);
    v.panel_fill = p.paper;
    v.window_fill = p.card;
    v.extreme_bg_color = p.card;
    v.faint_bg_color = p.paper2;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = egui::Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.line);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.ink);
    v.widgets.inactive.bg_fill = p.card;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.line_strong);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.ink);
    v.widgets.hovered.bg_fill = p.paper2;
    v.widgets.hovered.weak_bg_fill = p.paper2;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.faint);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.ink);
    v.widgets.active.bg_fill = p.paper;
    v.widgets.active.weak_bg_fill = p.paper;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.ink);
    v.widgets.open.bg_fill = p.paper2;
    v.widgets.open.weak_bg_fill = p.paper2;
    v.window_stroke = egui::Stroke::new(1.0, p.line_strong);
    v.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 120 } else { 40 }),
    };
    v.menu_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(v);
}

pub fn install_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(10.0, 6.0);
        s.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 6.0,
            handle_min_length: 28.0,
            ..egui::style::ScrollStyle::floating()
        };
        s.interaction.tooltip_delay = 0.4;
    });
}
