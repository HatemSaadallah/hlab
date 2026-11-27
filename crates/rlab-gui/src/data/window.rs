//! The Data & models window: browse the project's data files in a table with column
//! statistics, search and pull datasets and models from Hugging Face and Kaggle, and
//! see what has been pulled (source, revision, licence).

use std::path::Path;
use std::sync::{Arc, Mutex};

use egui::{RichText, Ui};
use rlab_core::data::sources::{self, Asset, Listing, SourceRef};
use rlab_core::data::table::{self, ColumnStats, Table};

use crate::data::view::{hub_sign_in, human_size, pulled, rows_table, stats_strip};
use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;

const PAGE: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Browse,
    HuggingFace,
    Kaggle,
    Pulled,
}

type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

#[derive(Default)]
pub struct DataWindow {
    pub open: bool,
    tab: Tab,
    selected: Option<String>,
    table: Option<Result<(Table, Vec<ColumnStats>), String>>,
    page: usize,
    query: String,
    hf_asset_model: bool,
    results: Slot<Vec<Listing>>,
    searching: bool,
    pulling: Slot<String>,
    pull_running: Option<String>,
    notice: Option<(String, bool)>,
}

impl DataWindow {
    pub fn show(&mut self, ctx: &egui::Context, root: &Path) {
        if !self.open {
            return;
        }
        self.collect(root);
        let mut open = self.open;
        egui::Window::new(format!("{}  Data & models", icons::DATABASE))
            .open(&mut open)
            .default_size([1040.0, 660.0])
            .show(ctx, |ui| {
                kit::tab_bar(
                    ui,
                    &mut self.tab,
                    &[
                        (Tab::Browse, icons::TABLE, "Browse"),
                        (Tab::HuggingFace, icons::HUGGING, "Hugging Face"),
                        (Tab::Kaggle, icons::DATABASE, "Kaggle"),
                        (Tab::Pulled, icons::LIST_CHECKS, "Pulled"),
                    ],
                );
                ui.add_space(8.0);
                if let Some((text, error)) = &self.notice {
                    ui.label(RichText::new(text).color(if *error {
                        theme::DANGER
                    } else {
                        theme::SUCCESS
                    }));
                }
                match self.tab {
                    Tab::Browse => self.browse(ui, root),
                    Tab::HuggingFace => self.hub(ui, root, false),
                    Tab::Kaggle => self.hub(ui, root, true),
                    Tab::Pulled => pulled(ui, root),
                }
            });
        self.open = open;
    }

    fn browse(&mut self, ui: &mut Ui, root: &Path) {
        let files = table::data_files(root);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(260.0);
                kit::section_label(ui, &format!("Files ({})", files.len()));
                if files.is_empty() {
                    ui.label(kit::muted("No data files yet. Pull a dataset, or put CSV, JSONL, JSON or Parquet files in data/."));
                }
                egui::ScrollArea::vertical().id_salt("data-files").max_height(520.0).show(ui, |ui| {
                    for (path, size) in &files {
                        let selected = self.selected.as_deref() == Some(path.as_str());
                        let label = RichText::new(format!("{}  {path}", icons::FILE_TEXT)).size(12.0);
                        let response = ui.add(egui::Button::selectable(selected, label).frame_when_inactive(false)).on_hover_text(human_size(*size));
                        if response.clicked() {
                            self.selected = Some(path.clone());
                            self.page = 0;
                            self.table = Some(table::load(&root.join(path)).map(|table| {
                                let stats = table::stats(&table);
                                (table, stats)
                            }).map_err(|err| err.to_string()));
                        }
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| self.viewer(ui));
        });
    }

    fn viewer(&mut self, ui: &mut Ui) {
        let Some(loaded) = &self.table else {
            ui.label(kit::muted("Select a file to view it."));
            return;
        };
        let (table, stats) = match loaded {
            Ok(pair) => pair,
            Err(err) => {
                ui.label(RichText::new(err).color(theme::DANGER));
                return;
            }
        };
        let total = table.rows.len();
        let more = if table.truncated {
            format!(" (first {total} loaded)")
        } else {
            String::new()
        };
        ui.label(
            RichText::new(format!(
                "{} rows × {} columns{more}",
                total,
                table.columns.len()
            ))
            .font(theme::medium(13.0)),
        );
        stats_strip(ui, stats);
        ui.add_space(6.0);
        let pages = total.div_ceil(PAGE).max(1);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.page > 0, egui::Button::new("◀"))
                .clicked()
            {
                self.page -= 1;
            }
            ui.label(kit::muted(format!("page {} of {pages}", self.page + 1)));
            if ui
                .add_enabled(self.page + 1 < pages, egui::Button::new("▶"))
                .clicked()
            {
                self.page += 1;
            }
        });
        rows_table(ui, table, self.page);
    }

    fn hub(&mut self, ui: &mut Ui, root: &Path, kaggle: bool) {
        hub_sign_in(ui, kaggle);
        ui.horizontal(|ui| {
            let hint = if kaggle {
                "Search Kaggle datasets"
            } else {
                "Search the Hugging Face Hub"
            };
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(hint)
                    .desired_width(380.0),
            );
            if !kaggle {
                ui.selectable_value(&mut self.hf_asset_model, false, "Datasets");
                ui.selectable_value(&mut self.hf_asset_model, true, "Models");
            }
            let enter =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if (kit::button(ui, icons::SEARCH, "Search").clicked() || enter)
                && !self.query.trim().is_empty()
            {
                self.search(ui.ctx(), kaggle);
            }
            if self.searching {
                ui.add(egui::Spinner::new());
            }
        });
        if let Some(name) = &self.pull_running {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label(kit::muted(format!(
                    "Downloading {name}… large repositories can take a while."
                )));
            });
        }
        let results = self.results.lock().expect("results lock").clone();
        match results {
            Some(Ok(listings)) => self.listings(ui, root, &listings, kaggle),
            Some(Err(err)) => {
                ui.label(RichText::new(err).color(theme::DANGER));
            }
            None => {}
        }
    }

    fn listings(&mut self, ui: &mut Ui, root: &Path, listings: &[Listing], kaggle: bool) {
        let asset = if self.hf_asset_model && !kaggle {
            Asset::Model
        } else {
            Asset::Dataset
        };
        egui::ScrollArea::vertical()
            .id_salt("hub-results")
            .show(ui, |ui| {
                for item in listings {
                    kit::card(false).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&item.id).font(theme::semibold(13.5)));
                                let likes = if item.likes > 0 {
                                    format!("  ·  {} likes", item.likes)
                                } else {
                                    String::new()
                                };
                                ui.label(
                                    kit::muted(format!(
                                        "{} downloads{likes}  ·  {}",
                                        item.downloads, item.detail
                                    ))
                                    .size(11.5),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let busy = self.pull_running.is_some();
                                    if ui
                                        .add_enabled_ui(!busy, |ui| {
                                            kit::button(ui, icons::DOWNLOAD, "Pull")
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        let prefix = if kaggle { "kaggle" } else { "hf" };
                                        self.pull(
                                            ui.ctx(),
                                            root,
                                            &format!("{prefix}:{}", item.id),
                                            asset,
                                        );
                                    }
                                },
                            );
                        });
                    });
                    ui.add_space(4.0);
                }
            });
    }

    fn search(&mut self, ctx: &egui::Context, kaggle: bool) {
        self.searching = true;
        *self.results.lock().expect("results lock") = None;
        let slot = Arc::clone(&self.results);
        let query = self.query.trim().to_string();
        let asset = if self.hf_asset_model {
            Asset::Model
        } else {
            Asset::Dataset
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = if kaggle {
                sources::search_kaggle(&query)
            } else {
                sources::search_hf(&query, asset)
            };
            *slot.lock().expect("results lock") = Some(outcome.map_err(|err| err.to_string()));
            ctx.request_repaint();
        });
    }

    fn pull(&mut self, ctx: &egui::Context, root: &Path, source: &str, asset: Asset) {
        let parsed = match SourceRef::parse(source) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.notice = Some((err.to_string(), true));
                return;
            }
        };
        self.pull_running = Some(source.to_string());
        let slot = Arc::clone(&self.pulling);
        let root = root.to_path_buf();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = sources::pull(&root, &parsed, asset)
                .map(|pulled| {
                    format!(
                        "Pulled {} into {} (licence {}).",
                        pulled.source,
                        pulled.path,
                        pulled.license.as_deref().unwrap_or("unknown")
                    )
                })
                .map_err(|err| err.to_string());
            *slot.lock().expect("pull lock") = Some(outcome);
            ctx.request_repaint();
        });
    }

    fn collect(&mut self, _root: &Path) {
        if self.results.lock().expect("results lock").is_some() {
            self.searching = false;
        }
        if let Some(outcome) = self.pulling.lock().expect("pull lock").take() {
            self.pull_running = None;
            self.notice = Some(match outcome {
                Ok(text) => (text, false),
                Err(err) => (err, true),
            });
        }
    }
}
