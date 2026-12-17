//! Colours + global egui styling.

use crate::model::Category;
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x1b);
pub const PANEL: Color32 = Color32::from_rgb(0x19, 0x1c, 0x22);
pub const CARD: Color32 = Color32::from_rgb(0x20, 0x24, 0x2c);
pub const CARD_HI: Color32 = Color32::from_rgb(0x2a, 0x2f, 0x3a);
pub const INPUT: Color32 = Color32::from_rgb(0x13, 0x16, 0x1b);
pub const BORDER: Color32 = Color32::from_rgb(0x2c, 0x32, 0x3d);
pub const BORDER_HI: Color32 = Color32::from_rgb(0x45, 0x4e, 0x5e);
pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xeb, 0xf1);
pub const MUTED: Color32 = Color32::from_rgb(0x8a, 0x93, 0xa3);
pub const FAINT: Color32 = Color32::from_rgb(0x5c, 0x64, 0x75);
pub const ACCENT: Color32 = Color32::from_rgb(0x7a, 0xa2, 0xf7);
pub const GREEN: Color32 = Color32::from_rgb(0x9e, 0xce, 0x6a);
pub const AMBER: Color32 = Color32::from_rgb(0xe0, 0xaf, 0x68);
pub const RED: Color32 = Color32::from_rgb(0xf7, 0x76, 0x8e);
pub const PURPLE: Color32 = Color32::from_rgb(0xbb, 0x9a, 0xf7);

pub const PALETTE: [Color32; 8] = [
    Color32::from_rgb(0x7a, 0xa2, 0xf7), // blue
    Color32::from_rgb(0xbb, 0x9a, 0xf7), // purple
    Color32::from_rgb(0x7d, 0xcf, 0xff), // sky
    Color32::from_rgb(0x9e, 0xce, 0x6a), // green
    Color32::from_rgb(0xe0, 0xaf, 0x68), // amber
    Color32::from_rgb(0xf7, 0x76, 0x8e), // pink
    Color32::from_rgb(0xff, 0x9e, 0x64), // orange
    Color32::from_rgb(0x73, 0xda, 0xca), // mint
];

pub fn project_color(idx: u8) -> Color32 {
    PALETTE[(idx as usize) % PALETTE.len()]
}

pub fn category_color(c: Category) -> Color32 {
    match c {
        Category::Projects => ACCENT,
        Category::Growth => GREEN,
        Category::Health => Color32::from_rgb(0xff, 0x9e, 0x64),
    }
}

/// Linear blend between two colours (`t` in 0..=1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

/// Same colour with a different alpha.
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();

    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = INPUT;
    v.faint_bg_color = CARD;
    v.hyperlink_color = ACCENT;
    v.error_fg_color = RED;
    v.warn_fg_color = AMBER;
    v.selection.bg_fill = alpha(ACCENT, 70);
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let w = &mut v.widgets;

    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = CornerRadius::same(8);

    w.inactive.bg_fill = CARD;
    w.inactive.weak_bg_fill = CARD;
    w.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.corner_radius = CornerRadius::same(8);
    w.inactive.expansion = 0.0;

    w.hovered.bg_fill = CARD_HI;
    w.hovered.weak_bg_fill = CARD_HI;
    w.hovered.bg_stroke = Stroke::new(1.0, BORDER_HI);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.corner_radius = CornerRadius::same(8);
    w.hovered.expansion = 0.0;

    w.active.bg_fill = CARD_HI;
    w.active.weak_bg_fill = CARD_HI;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.0, TEXT);
    w.active.corner_radius = CornerRadius::same(8);
    w.active.expansion = 0.0;

    w.open.bg_fill = CARD_HI;
    w.open.weak_bg_fill = CARD_HI;
    w.open.bg_stroke = Stroke::new(1.0, BORDER_HI);
    w.open.fg_stroke = Stroke::new(1.0, TEXT);
    w.open.corner_radius = CornerRadius::same(8);

    // Menus / popups / tooltips
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    v.popup_shadow = v.window_shadow;

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    style.spacing.combo_width = 110.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(20.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}
