//! The New card dialog: pick a kind, name the card, and optionally tell the agent what
//! to do, then create it or create it and start the agent at once.

use std::path::Path;

use egui::{CornerRadius, RichText, Stroke, Ui, vec2};
use rlab_core::project::card::Kind;

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

/// What the dialog produced.
pub struct Created {
    pub card_id: String,
    /// The researcher's first instruction for the agent, if they wrote one.
    pub prompt: Option<String>,
    pub start_agent: bool,
}

#[derive(Default)]
pub struct NewCard {
    pub open: bool,
    kind: Option<Kind>,
    title: String,
    prompt: String,
    parent: String,
    error: Option<String>,
}

fn describe(kind: Kind) -> &'static str {
    match kind {
        Kind::Experiment => "Test one hypothesis against a baseline",
        Kind::Finetune => "Adapt a model to a dataset",
        Kind::Eval => "Measure models on fixed benchmarks",
        Kind::Data => "Build a clean, documented dataset",
        Kind::Sweep => "Grid of variants across seeds",
        Kind::Reproduce => "Re-implement a paper's result",
        Kind::Feature => "Research tooling, test-first",
        Kind::Lit => "Structured notes on a paper",
        Kind::Deck => "Presentation or slide deck from results",
    }
}

impl NewCard {
    pub fn show(&mut self, ctx: &egui::Context, root: &Path, sweeps: &[String]) -> Option<Created> {
        let mut created = None;
        let mut open = self.open;
        egui::Window::new("New card")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                kit::section_label(ui, "Kind");
                self.kind_grid(ui);
                kit::section_label(ui, "Title");
                ui.add(
                    egui::TextEdit::singleline(&mut self.title)
                        .hint_text("e.g. Does LR warmup reduce early loss spikes?")
                        .desired_width(f32::INFINITY),
                );
                kit::section_label(ui, "What should the agent do? (optional)");
                ui.add(
                    egui::TextEdit::multiline(&mut self.prompt)
                        .hint_text("Context, data, constraints… The agent still asks before deciding budget, metric, data or models.")
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                self.parent_choice(ui, sweeps);
                ui.add_space(10.0);
                created = self.buttons(ui, root);
                if let Some(error) = &self.error {
                    ui.label(RichText::new(error).color(theme::DANGER));
                }
            });
        self.open = open && created.is_none();
        created
    }

    fn kind_grid(&mut self, ui: &mut Ui) {
        let current = *self.kind.get_or_insert(Kind::Experiment);
        egui::Grid::new("kinds")
            .num_columns(2)
            .spacing([8.0, 8.0])
            .show(ui, |ui| {
                for (index, kind) in Kind::ALL.into_iter().enumerate() {
                    if kind_tile(ui, kind, kind == current).clicked() {
                        self.kind = Some(kind);
                    }
                    if index % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
    }

    fn parent_choice(&mut self, ui: &mut Ui, sweeps: &[String]) {
        if sweeps.is_empty() {
            return;
        }
        kit::section_label(ui, "Part of a sweep");
        let shown = if self.parent.is_empty() {
            "none"
        } else {
            self.parent.as_str()
        };
        egui::ComboBox::from_id_salt("parent")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.parent, String::new(), "none");
                for sweep in sweeps {
                    ui.selectable_value(&mut self.parent, sweep.clone(), sweep);
                }
            });
    }

    fn buttons(&mut self, ui: &mut Ui, root: &Path) -> Option<Created> {
        let ready = !self.title.trim().is_empty();
        let mut start_agent = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled_ui(ready, |ui| {
                    kit::primary_button(ui, icons::PLAY, "Create & start agent")
                })
                .inner
                .clicked()
            {
                start_agent = Some(true);
            }
            if ui
                .add_enabled_ui(ready, |ui| kit::button(ui, icons::PLUS, "Create"))
                .inner
                .clicked()
            {
                start_agent = Some(false);
            }
        });
        let start_agent = start_agent?;
        let kind = self.kind.unwrap_or(Kind::Experiment);
        let parent = (!self.parent.is_empty()).then_some(self.parent.as_str());
        match rlab_core::project::scaffold::new_card(root, kind, &self.title, parent) {
            Ok(card) => {
                let prompt =
                    (!self.prompt.trim().is_empty()).then(|| self.prompt.trim().to_string());
                self.title.clear();
                self.prompt.clear();
                self.error = None;
                Some(Created {
                    card_id: card.meta.id,
                    prompt,
                    start_agent,
                })
            }
            Err(err) => {
                self.error = Some(err.to_string());
                None
            }
        }
    }
}

fn kind_tile(ui: &mut Ui, kind: Kind, selected: bool) -> egui::Response {
    let color = theme::kind_color(kind);
    let stroke = if selected {
        Stroke::new(1.5, theme::ACCENT)
    } else {
        Stroke::new(1.0, theme::BORDER)
    };
    let fill = if selected {
        theme::BG_RAISED
    } else {
        theme::BG_SURFACE
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(245.0);
            ui.horizontal(|ui| {
                kit::icon_chip(ui, theme::kind_icon(kind), color, 26.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                    ui.label(RichText::new(kind.name()).font(theme::semibold(13.0)));
                    ui.label(kit::muted(describe(kind)).size(11.5));
                });
            });
        })
        .response;
    response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
