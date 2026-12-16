//! Design tokens y estilo global de AXWorkspace (egui 0.38).
use crate::config::UiDensity;
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, Theme, Visuals};
use std::path::PathBuf;
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(16, 18, 23); // #101217
pub const SURFACE: Color32 = Color32::from_rgb(26, 30, 39); // #1A1E27
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(34, 39, 51);
pub const SURFACE_DEEP: Color32 = Color32::from_rgb(19, 21, 27);
pub const BORDER: Color32 = Color32::from_rgb(48, 52, 62); // #30343E
pub const BORDER_SOFT: Color32 = Color32::from_rgb(38, 42, 52);
pub const ACCENT: Color32 = Color32::from_rgb(99, 102, 241); // #6366F1
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(165, 180, 252);
pub fn accent_dim() -> Color32 {
    Color32::from_rgba_unmultiplied(99, 102, 241, 42)
}
pub const TEXT: Color32 = Color32::from_rgb(241, 245, 249); // #F1F5F9
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184); // #94A3B8
pub const TEXT_FAINT: Color32 = Color32::from_rgb(100, 116, 139);
pub const SUCCESS: Color32 = Color32::from_rgb(74, 222, 128);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
pub const ERROR: Color32 = Color32::from_rgb(248, 113, 113);
pub const WHITE: Color32 = Color32::from_rgb(255, 255, 255);

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn tint(color: Color32, alpha: u8) -> Color32 {
    with_alpha(color, alpha)
}

fn widget(
    visuals: &mut egui::style::WidgetVisuals,
    bg_fill: Color32,
    weak_bg_fill: Color32,
    fg: Color32,
    stroke: Color32,
    radius: u8,
) {
    visuals.bg_fill = bg_fill;
    visuals.weak_bg_fill = weak_bg_fill;
    visuals.fg_stroke = Stroke::new(1.0, fg);
    visuals.bg_stroke = Stroke::new(1.0, stroke);
    visuals.corner_radius = CornerRadius::same(radius);
    visuals.expansion = 0.0;
}

pub fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.faint_bg_color = Color32::from_rgb(22, 25, 33);
    v.extreme_bg_color = Color32::from_rgb(12, 14, 18);
    v.text_edit_bg_color = Some(Color32::from_rgb(15, 17, 22));
    v.hyperlink_color = ACCENT_LIGHT;
    v.warn_fg_color = WARN;
    v.error_fg_color = ERROR;
    v.weak_text_color = Some(TEXT_MUTED);
    v.override_text_color = Some(TEXT);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.selection.bg_fill = with_alpha(ACCENT, 96);
    v.selection.stroke = Stroke::new(1.0, ACCENT_LIGHT);
    v.button_frame = true;
    v.collapsing_header_frame = false;

    widget(
        &mut v.widgets.noninteractive,
        SURFACE,
        SURFACE_DEEP,
        TEXT,
        BORDER,
        8,
    );
    widget(
        &mut v.widgets.inactive,
        SURFACE_RAISED,
        SURFACE,
        TEXT,
        BORDER,
        8,
    );
    widget(
        &mut v.widgets.hovered,
        Color32::from_rgb(42, 48, 63),
        SURFACE_RAISED,
        WHITE,
        ACCENT,
        8,
    );
    widget(
        &mut v.widgets.active,
        with_alpha(ACCENT, 54),
        with_alpha(ACCENT, 34),
        WHITE,
        ACCENT_LIGHT,
        8,
    );
    widget(
        &mut v.widgets.open,
        with_alpha(ACCENT, 46),
        with_alpha(ACCENT, 30),
        WHITE,
        ACCENT,
        8,
    );
    v
}

pub fn apply_density(ctx: &egui::Context, density: UiDensity) {
    ctx.style_mut_of(Theme::Dark, |style| {
        style.visuals = visuals();
        style.spacing.item_spacing = match density {
            UiDensity::Comfortable => egui::vec2(9.0, 7.0),
            UiDensity::Compact => egui::vec2(7.0, 5.0),
        };
        style.spacing.button_padding = match density {
            UiDensity::Comfortable => egui::vec2(10.0, 5.0),
            UiDensity::Compact => egui::vec2(8.0, 3.0),
        };
        style.spacing.menu_margin = egui::Margin::same(6);
        style.spacing.window_margin = egui::Margin::same(12);
        style.animation_time = 0.08;
    });
}

pub fn apply_theme(ctx: &egui::Context, density: UiDensity) {
    ctx.set_fonts(font_definitions());
    ctx.style_mut_of(Theme::Dark, |style| {
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(21.0));
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        style.visuals = visuals();
    });
    apply_density(ctx, density);
}

fn windows_font(name: &str) -> Option<Vec<u8>> {
    let root = std::env::var_os("WINDIR")
        .or_else(|| std::env::var_os("SystemRoot"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    std::fs::read(root.join("Fonts").join(name)).ok()
}

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    if let Some(bytes) = windows_font("segoeui.ttf") {
        fonts.font_data.insert(
            "Segoe UI".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.insert(0, "Segoe UI".to_owned());
        }
    }
    for name in ["CascadiaMono.ttf", "Consolas.ttf"] {
        if let Some(bytes) = windows_font(name) {
            fonts.font_data.insert(
                name.to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.insert(0, name.to_owned());
            }
            break;
        }
    }
    fonts
}
