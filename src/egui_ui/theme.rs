use egui::{Color32, FontFamily, FontId, TextStyle, Visuals};

pub const ACCENT: Color32 = Color32::from_rgb(0, 120, 212);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(30, 144, 255);
pub const BG_DARK: Color32 = Color32::from_rgb(30, 30, 30);
pub const BG_PANEL: Color32 = Color32::from_rgb(42, 42, 42);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 230, 230);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(160, 160, 160);
pub const SUCCESS: Color32 = Color32::from_rgb(76, 175, 80);
pub const WARNING: Color32 = Color32::from_rgb(255, 152, 0);
pub const ERROR: Color32 = Color32::from_rgb(244, 67, 54);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_DARK;
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(55, 55, 55);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(65, 65, 65);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.4);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(14.0, FontFamily::Monospace),
    );
    ctx.set_style(style);
}
