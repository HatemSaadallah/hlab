//! The prompt box: where the researcher tells the agent what to do. Enter sends,
//! Shift+Enter starts a new line.

use egui::{Color32, CornerRadius, Frame, Key, Margin, Modifiers, RichText, Stroke, Ui, vec2};

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

/// Draw the prompt box. Returns the text when the researcher sends it.
pub fn show(
    ui: &mut Ui,
    id_salt: &str,
    draft: &mut String,
    enabled: bool,
    hint: &str,
) -> Option<String> {
    let id = ui.make_persistent_id(("composer", id_salt));
    let focused = ui.memory(|memory| memory.has_focus(id));
    // Take plain Enter before the text box sees it, so it sends instead of breaking
    // the line; Shift+Enter still reaches the text box.
    let enter =
        enabled && focused && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
    let border = if focused {
        theme::ACCENT
    } else {
        theme::BORDER_STRONG
    };
    let mut send = false;
    Frame::new()
        .fill(theme::BG_BASE)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(theme::RADIUS_LG))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            let editor = egui::TextEdit::multiline(draft)
                .id(id)
                .hint_text(RichText::new(hint).color(theme::TEXT_MUTED))
                .frame(egui::Frame::NONE)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .font(egui::FontId::proportional(14.0));
            ui.add_enabled(enabled, editor);
            ui.horizontal(|ui| {
                ui.label(kit::muted("Enter to send · Shift+Enter for a new line").size(11.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ready = enabled && !draft.trim().is_empty();
                    let fill = if ready {
                        theme::ACCENT
                    } else {
                        theme::BG_RAISED
                    };
                    let button = egui::Button::new(
                        RichText::new(icons::SEND).size(15.0).color(Color32::WHITE),
                    )
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(theme::RADIUS_MD))
                    .min_size(vec2(32.0, 28.0));
                    send = ui
                        .add_enabled(ready, button)
                        .on_hover_text("Send")
                        .clicked();
                });
            });
        });
    if (send || enter) && !draft.trim().is_empty() {
        return Some(std::mem::take(draft).trim().to_string());
    }
    None
}
