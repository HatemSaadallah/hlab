//! Small reusable pieces built on the design tokens: pills, section labels, cards,
//! icon buttons and the segmented tab bar.

use egui::{Color32, CornerRadius, Frame, Margin, Response, RichText, Sense, Stroke, Ui, vec2};

use crate::ui::theme;

/// A rounded label on a tinted background, e.g. a status.
pub fn pill(ui: &mut Ui, icon: &str, text: &str, color: Color32) -> Response {
    let label = if icon.is_empty() {
        text.to_string()
    } else {
        format!("{icon} {text}")
    };
    Frame::new()
        .fill(theme::tint(color))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).font(theme::medium(11.5)).color(color))
        })
        .response
}

/// An upper-case caption that starts a section.
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::semibold(10.5))
            .extra_letter_spacing(0.8)
            .color(theme::TEXT_MUTED),
    );
}

/// The frame used for cards and grouped content.
pub fn card(selected: bool) -> Frame {
    let stroke = if selected {
        Stroke::new(1.0, theme::ACCENT)
    } else {
        Stroke::new(1.0, theme::BORDER)
    };
    let fill = if selected {
        theme::BG_RAISED
    } else {
        theme::BG_SURFACE
    };
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(Margin::same(10))
}

/// A square icon chip in a kind or status colour.
pub fn icon_chip(ui: &mut Ui, icon: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(theme::RADIUS_SM),
        theme::tint(color),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(size * 0.6),
        color,
    );
}

/// A flat button showing an icon, with a tooltip.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(icon).size(15.0))
            .frame(false)
            .min_size(vec2(26.0, 26.0)),
    )
    .on_hover_text(tooltip)
}

/// A primary action: accent fill, white text.
pub fn primary_button(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let label = RichText::new(format!("{icon}  {text}"))
        .font(theme::medium(13.0))
        .color(Color32::WHITE);
    ui.add(
        egui::Button::new(label)
            .fill(theme::ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(theme::RADIUS_SM))
            .min_size(vec2(0.0, 30.0)),
    )
}

/// A secondary action with an icon.
pub fn button(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let label = if icon.is_empty() {
        text.to_string()
    } else {
        format!("{icon}  {text}")
    };
    ui.add(
        egui::Button::new(RichText::new(label).font(theme::medium(12.5))).min_size(vec2(0.0, 28.0)),
    )
}

/// A segmented control: one selected value among labelled options.
pub fn tab_bar<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, options: &[(T, &str, &str)]) {
    Frame::new()
        .fill(theme::BG_BASE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, icon, label) in options {
                    let selected = *current == *value;
                    let color = if selected {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    let text = RichText::new(format!("{icon}  {label}"))
                        .font(theme::medium(12.5))
                        .color(color);
                    let fill = if selected {
                        theme::BG_RAISED
                    } else {
                        Color32::TRANSPARENT
                    };
                    let button = egui::Button::new(text)
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(theme::RADIUS_SM))
                        .min_size(vec2(0.0, 26.0));
                    if ui.add(button).clicked() {
                        *current = *value;
                    }
                }
            });
        });
}

/// A thin horizontal progress bar.
pub fn progress(ui: &mut Ui, fraction: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), theme::BORDER);
    let mut done = rect;
    done.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    painter.rect_filled(done, CornerRadius::same(2), color);
}

/// Muted secondary text.
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(theme::TEXT_MUTED)
}

/// Monospace text for ids and paths.
pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .monospace()
        .size(11.5)
        .color(theme::TEXT_SECONDARY)
}

/// A square icon button for the navigation rail, highlighted when its view is open,
/// with an optional count badge.
pub fn rail_button(ui: &mut Ui, icon: &str, tooltip: &str, active: bool, badge: usize) -> Response {
    let size = vec2(38.0, 38.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let fill = if active {
        theme::tint(theme::ACCENT)
    } else if response.hovered() {
        theme::BG_RAISED
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS_MD), fill);
    let color = if active {
        theme::ACCENT
    } else if response.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(19.0),
        color,
    );
    if badge > 0 {
        let center = rect.right_top() + vec2(-8.0, 8.0);
        painter.circle_filled(center, 7.5, theme::WARNING);
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            badge.min(99).to_string(),
            theme::semibold(9.5),
            theme::BG_BASE,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}
