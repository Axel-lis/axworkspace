//! Widgets reutilizables con el lenguaje visual de AXWorkspace.
use super::icons::{paint, paint_filled, Icon};
use super::theme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Margin, Painter, Rect, RichText, Sense,
    Stroke, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn card_frame(fill: Color32, highlighted: bool) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(
            1.0,
            if highlighted {
                theme::ACCENT
            } else {
                theme::BORDER
            },
        ))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(12, 10))
}

pub fn show_card<R>(
    ui: &mut Ui,
    fill: Color32,
    highlighted: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    card_frame(fill, highlighted).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add_contents(ui)
    })
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let font = FontId::proportional(11.0);
    let text_width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(text_width + 16.0, 22.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), theme::tint(color, 28));
    painter.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, theme::tint(color, 110)),
        egui::StrokeKind::Inside,
    );
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    response
}

pub fn status_dot(ui: &mut Ui, color: Color32, label: &str) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, color);
    if !label.is_empty() {
        let _ = response.on_hover_text(label.to_owned());
    }
}

pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    selected: bool,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 32.0), sense);
    let painter = ui.painter();
    let fill = if selected {
        theme::accent_dim()
    } else if response.hovered() && enabled {
        theme::SURFACE_RAISED
    } else {
        Color32::TRANSPARENT
    };
    let stroke_color = if selected {
        theme::ACCENT
    } else if enabled {
        theme::BORDER
    } else {
        theme::BORDER_SOFT
    };
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(7.0);
    let color = if enabled {
        if selected { theme::ACCENT_LIGHT } else { theme::TEXT }
    } else {
        theme::TEXT_FAINT
    };
    if icon == Icon::Star {
        paint_filled(painter, inner, icon, color, selected);
    } else {
        paint(painter, inner, icon, color);
    }
    if tooltip.is_empty() {
        response
    } else if enabled {
        response.on_hover_text(tooltip.to_owned())
    } else {
        response.on_disabled_hover_text(tooltip.to_owned())
    }
}

pub fn action_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    min_width: f32,
    tooltip: &str,
) -> egui::Response {
    let font = FontId::proportional(13.5);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let icon_extra = if icon.is_some() { 34.0 } else { 24.0 };
    let width = (text_width + icon_extra).max(min_width);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, stroke, fg) = match kind {
        ButtonKind::Primary => {
            if !enabled {
                (theme::tint(theme::ACCENT, 70), theme::BORDER, theme::TEXT_FAINT)
            } else if pressed {
                (theme::with_alpha(theme::ACCENT, 190), theme::ACCENT_LIGHT, theme::WHITE)
            } else if hovered {
                (Color32::from_rgb(116, 120, 255), theme::ACCENT_LIGHT, theme::WHITE)
            } else {
                (theme::ACCENT, theme::ACCENT, theme::WHITE)
            }
        }
        ButtonKind::Secondary => {
            if !enabled {
                (theme::SURFACE_DEEP, theme::BORDER_SOFT, theme::TEXT_FAINT)
            } else if pressed {
                (theme::tint(theme::ACCENT, 60), theme::ACCENT, theme::WHITE)
            } else if hovered {
                (theme::SURFACE_RAISED, theme::ACCENT, theme::TEXT)
            } else {
                (theme::SURFACE, theme::BORDER, theme::TEXT)
            }
        }
        ButtonKind::Ghost => {
            if !enabled {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, theme::TEXT_FAINT)
            } else if hovered || pressed {
                (theme::SURFACE_RAISED, theme::BORDER, theme::TEXT)
            } else {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, theme::TEXT_MUTED)
            }
        }
        ButtonKind::Danger => {
            if !enabled {
                (theme::SURFACE_DEEP, theme::BORDER_SOFT, theme::TEXT_FAINT)
            } else if hovered {
                (theme::tint(theme::ERROR, 44), theme::ERROR, theme::ERROR)
            } else {
                (theme::tint(theme::ERROR, 26), theme::tint(theme::ERROR, 120), theme::ERROR)
            }
        }
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    let mut text_x = rect.min.x + 12.0;
    if let Some(icon) = icon {
        let icon_rect = Rect::from_min_size(
            egui::pos2(rect.min.x + 10.0, rect.center().y - 8.0),
            Vec2::splat(16.0),
        );
        paint(painter, icon_rect, icon, fg);
        text_x = rect.min.x + 34.0;
    }
    painter.text(
        egui::pos2(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if tooltip.is_empty() {
        response
    } else if enabled {
        response.on_hover_text(tooltip.to_owned())
    } else {
        response.on_disabled_hover_text(tooltip.to_owned())
    }
}

pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str)],
    selected: &mut T,
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(theme::SURFACE_DEEP)
        .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(3, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
                for (value, label) in options {
                    if ui.selectable_value(selected, *value, *label).clicked() {
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub fn section_header(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(9), theme::accent_dim());
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, theme::tint(theme::ACCENT, 120)),
            egui::StrokeKind::Inside,
        );
        paint(painter, rect.shrink(8.0), icon, theme::ACCENT_LIGHT);
        ui.vertical(|ui| {
            ui.label(RichText::new(title).strong().color(theme::TEXT));
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle).small().color(theme::TEXT_MUTED));
            }
        });
    });
    ui.add_space(4.0);
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(21.0).strong().color(theme::TEXT));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).color(theme::TEXT_MUTED));
    }
    ui.add_space(2.0);
}

pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, text: &str) {
    show_card(ui, theme::SURFACE, false, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(12), theme::accent_dim());
            paint(ui.painter(), rect.shrink(11.0), icon, theme::ACCENT_LIGHT);
            ui.add_space(8.0);
            ui.label(RichText::new(title).strong().size(15.0).color(theme::TEXT));
            ui.label(RichText::new(text).color(theme::TEXT_MUTED));
            ui.add_space(10.0);
        });
    });
}

pub fn truncate(painter: &Painter, text: &str, font: FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let width = painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    if width <= max_width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        let w = painter
            .layout_no_wrap(candidate.clone(), font.clone(), Color32::WHITE)
            .size()
            .x;
        if w <= max_width {
            return candidate;
        }
    }
    "…".to_owned()
}

pub fn paint_left_text(
    painter: &Painter,
    x: f32,
    y_center: f32,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) {
    let shown = truncate(painter, text, font.clone(), max_width);
    painter.text(
        egui::pos2(x, y_center),
        Align2::LEFT_CENTER,
        shown,
        font,
        color,
    );
}
