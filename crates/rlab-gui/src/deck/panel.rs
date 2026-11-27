//! The deck brief for a Deck card: audience, length, formats, look, which results to
//! include and free-text requirements; plus render and open buttons.

use std::path::Path;
use std::sync::{Arc, Mutex};

use egui::{Color32, RichText, Ui};
use rlab_core::deck::{self, Brief, Format};
use rlab_core::project::Project;
use rlab_core::project::card::Status;

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

type Slot = Arc<Mutex<Option<Result<Vec<String>, String>>>>;

#[derive(Default)]
pub struct DeckPanel {
    card: Option<String>,
    brief: Brief,
    rendering: bool,
    result: Slot,
    notice: Option<(String, bool)>,
}

impl DeckPanel {
    pub fn show(&mut self, ui: &mut Ui, root: &Path, project: &Project, card_id: &str) {
        if self.card.as_deref() != Some(card_id) {
            self.brief = deck::load_brief(root, card_id)
                .ok()
                .flatten()
                .unwrap_or_default();
            self.card = Some(card_id.to_string());
            self.notice = None;
        }
        self.collect();
        kit::card(false).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("{}  Deck brief", icons::PRESENTATION))
                    .font(theme::semibold(14.0)),
            );
            ui.label(
                kit::muted(
                    "The agent writes slides to this brief, and the checker holds it to it.",
                )
                .size(11.5),
            );
            self.fields(ui, project);
            ui.add_space(6.0);
            self.buttons(ui, root, card_id);
            if let Some((text, error)) = &self.notice {
                ui.label(RichText::new(text).color(if *error {
                    theme::DANGER
                } else {
                    theme::SUCCESS
                }));
            }
        });
        ui.add_space(8.0);
    }

    fn fields(&mut self, ui: &mut Ui, project: &Project) {
        let brief = &mut self.brief;
        kit::section_label(ui, "Audience and purpose");
        ui.add(
            egui::TextEdit::singleline(&mut brief.audience)
                .hint_text("e.g. lab meeting, reviewers, a product team")
                .desired_width(f32::INFINITY),
        );
        ui.add(
            egui::TextEdit::singleline(&mut brief.purpose)
                .hint_text("What should they take away?")
                .desired_width(f32::INFINITY),
        );
        kit::section_label(ui, "Length");
        ui.horizontal(|ui| {
            let mut minutes = brief.minutes.unwrap_or(0);
            ui.add(
                egui::DragValue::new(&mut minutes)
                    .range(0..=120)
                    .suffix(" min"),
            );
            brief.minutes = (minutes > 0).then_some(minutes);
            let mut slides = brief.slides.unwrap_or(0);
            ui.add(
                egui::DragValue::new(&mut slides)
                    .range(0..=80)
                    .suffix(" slides"),
            );
            brief.slides = (slides > 0).then_some(slides);
            ui.label(kit::muted("0 = let the agent choose").size(11.0));
        });
        kit::section_label(ui, "Formats and look");
        ui.horizontal(|ui| {
            for format in Format::ALL {
                let mut on = brief.formats.contains(&format);
                if ui
                    .checkbox(&mut on, format.extension().to_uppercase())
                    .changed()
                {
                    brief.formats.retain(|known| *known != format);
                    if on {
                        brief.formats.push(format);
                    }
                }
            }
            ui.separator();
            ui.radio_value(&mut brief.theme, "dark".to_string(), "Dark");
            ui.radio_value(&mut brief.theme, "light".to_string(), "Light");
            let mut accent = parse_hex(&brief.accent).unwrap_or(theme::ACCENT);
            if ui.color_edit_button_srgba(&mut accent).changed() {
                brief.accent = format!("#{:02X}{:02X}{:02X}", accent.r(), accent.g(), accent.b());
            }
            ui.checkbox(&mut brief.speaker_notes, "Speaker notes");
        });
        kit::section_label(ui, "Results to include");
        for card in project
            .cards
            .iter()
            .filter(|card| card.meta.kind != rlab_core::project::card::Kind::Deck)
        {
            let mut on = brief.include.contains(&card.meta.id);
            let done = if card.meta.status == Status::Done {
                ""
            } else {
                "  (not done yet)"
            };
            if ui
                .checkbox(&mut on, format!("{}{done}", card.meta.title))
                .changed()
            {
                brief.include.retain(|id| id != &card.meta.id);
                if on {
                    brief.include.push(card.meta.id.clone());
                }
            }
        }
        kit::section_label(ui, "Requirements");
        ui.add(
            egui::TextEdit::multiline(&mut brief.requirements)
                .hint_text("Must include the ablation table; no more than one equation; end with next steps…")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
    }

    fn buttons(&mut self, ui: &mut Ui, root: &Path, card_id: &str) {
        ui.horizontal(|ui| {
            if kit::primary_button(ui, icons::SAVE, "Save brief").clicked() {
                self.notice = Some(match deck::save_brief(root, card_id, &self.brief) {
                    Ok(()) => ("Saved research/decks/<card>/brief.toml.".to_string(), false),
                    Err(err) => (err.to_string(), true),
                });
            }
            if self.rendering {
                ui.add(egui::Spinner::new());
            } else if kit::button(ui, icons::PLAY, "Render now")
                .on_hover_text("Render slides.md to the formats above")
                .clicked()
            {
                self.render(ui.ctx(), root, card_id);
            }
            let dir = deck::deck_dir(root, card_id);
            for format in Format::ALL {
                let file = dir.join(format!("deck.{}", format.extension()));
                if file.exists()
                    && kit::button(
                        ui,
                        icons::EYE,
                        &format!("Open {}", format.extension().to_uppercase()),
                    )
                    .clicked()
                {
                    open_file(&file);
                }
            }
        });
    }

    fn render(&mut self, ctx: &egui::Context, root: &Path, card_id: &str) {
        self.rendering = true;
        let slot = Arc::clone(&self.result);
        let (root, card, ctx) = (root.to_path_buf(), card_id.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let outcome = match deck::render(&root, &card) {
                Ok(Ok(files)) => Ok(files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect()),
                Ok(Err(problems)) => Err(problems.join("; ")),
                Err(err) => Err(err.to_string()),
            };
            *slot.lock().expect("deck lock") = Some(outcome);
            ctx.request_repaint();
        });
    }

    fn collect(&mut self) {
        if let Some(outcome) = self.result.lock().expect("deck lock").take() {
            self.rendering = false;
            self.notice = Some(match outcome {
                Ok(files) => (format!("Rendered {} file(s).", files.len()), false),
                Err(err) => (format!("Not rendered: {err}"), true),
            });
        }
    }
}

fn parse_hex(text: &str) -> Option<Color32> {
    let hex = text.trim_start_matches('#');
    let value = u32::from_str_radix(hex, 16).ok()?;
    (hex.len() == 6)
        .then(|| Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

fn open_file(path: &Path) {
    // The desktop's default app; nothing to report if none is set up.
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}
