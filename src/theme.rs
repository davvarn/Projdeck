use crate::config::ThemeMode;
use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_surface: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_input: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub accent_default: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                bg_canvas: Color32::from_rgb(15, 17, 23),
                bg_surface: Color32::from_rgb(21, 24, 33),
                bg_card: Color32::from_rgb(27, 31, 43),
                bg_card_hover: Color32::from_rgb(34, 40, 56),
                bg_input: Color32::from_rgb(18, 21, 30),
                border: Color32::from_rgb(42, 48, 66),
                border_strong: Color32::from_rgb(64, 74, 100),
                text_primary: Color32::from_rgb(241, 245, 249),
                text_secondary: Color32::from_rgb(156, 168, 190),
                text_muted: Color32::from_rgb(104, 116, 139),
                success: Color32::from_rgb(16, 185, 129),
                warning: Color32::from_rgb(245, 158, 11),
                danger: Color32::from_rgb(244, 63, 94),
                accent_default: Color32::from_rgb(99, 102, 241),
            },
            ThemeMode::Light => Self {
                bg_canvas: Color32::from_rgb(244, 246, 250),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_hover: Color32::from_rgb(248, 250, 252),
                bg_input: Color32::from_rgb(241, 245, 249),
                border: Color32::from_rgb(226, 232, 240),
                border_strong: Color32::from_rgb(190, 200, 216),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_secondary: Color32::from_rgb(71, 85, 105),
                text_muted: Color32::from_rgb(130, 144, 164),
                success: Color32::from_rgb(5, 150, 105),
                warning: Color32::from_rgb(217, 119, 6),
                danger: Color32::from_rgb(225, 29, 72),
                accent_default: Color32::from_rgb(79, 70, 229),
            },
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = Palette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    visuals.window_fill = p.bg_surface;
    visuals.panel_fill = p.bg_canvas;
    visuals.faint_bg_color = p.bg_surface;
    visuals.extreme_bg_color = p.bg_input;
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, p.border_strong);

    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.bg_card;
    visuals.widgets.inactive.weak_bg_fill = p.bg_card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.accent_default;
    visuals.widgets.active.weak_bg_fill = p.accent_default;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent_default);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = p.accent_default.gamma_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0, p.accent_default);

    let egui_theme = match mode {
        ThemeMode::Dark => egui::Theme::Dark,
        ThemeMode::Light => egui::Theme::Light,
    };
    ctx.set_theme(egui_theme);

    let mut style = (*ctx.style_of(egui_theme)).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    ctx.set_style_of(egui_theme, style);
}

/// Renders a crisp colored pill badge.
pub fn pill_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let bg = color.gamma_multiply(0.16);
    let border = color.gamma_multiply(0.42);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(text).size(11.0).strong().color(color))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

/// Renders a subtle muted metadata chip.
pub fn subtle_chip(ui: &mut egui::Ui, text: &str, p: &Palette) {
    egui::Frame::new()
        .fill(p.bg_input)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .size(11.0)
                        .color(p.text_secondary),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

/// Renders a primary solid-accent action button with pointer cursor.
pub fn primary_button(ui: &mut egui::Ui, label: &str, accent: Color32) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).strong().color(Color32::WHITE))
        .fill(accent)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Renders a refined tinted action pill button (subtle accent background + crisp border).
pub fn tinted_button(ui: &mut egui::Ui, label: &str, color: Color32) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).size(12.0).strong().color(color))
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(8));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Renders a crisp small ghost/outlined button for card toolbars.
pub fn card_action_button(ui: &mut egui::Ui, label: &str, p: &Palette) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(11.5)
            .color(p.text_secondary),
    )
    .fill(p.bg_input)
    .stroke(Stroke::new(1.0, p.border))
    .corner_radius(CornerRadius::same(6));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}
