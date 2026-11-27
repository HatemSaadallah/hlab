//! Pieces of the Data & models window: column statistics, the rows table, the pulled
//! list and the hubs' sign-in status.

use std::path::Path;

use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use rlab_core::data::sources::{self};
use rlab_core::data::table::{ColumnStats, Table};

use crate::ui::icons;
use crate::ui::kit;
use crate::ui::theme;
use rlab_core::types::Asset;

const PAGE: usize = 100;

pub fn hub_sign_in(ui: &mut Ui, kaggle: bool) {
    if kaggle {
        if sources::kaggle_configured() {
            kit::pill(
                ui,
                icons::CHECK_CIRCLE,
                "Kaggle token found",
                theme::SUCCESS,
            );
        } else {
            kit::pill(ui, icons::WARNING, "No Kaggle token", theme::WARNING);
            ui.label(kit::muted("Create an API token at kaggle.com → Settings, and save it to ~/.kaggle/access_token."));
        }
    } else {
        ui.horizontal(|ui| {
            ui.label(kit::muted(
                "Public repositories need no sign-in. For gated or private ones:",
            ));
            if kit::button(ui, icons::USER, "Sign in to Hugging Face…").clicked() {
                crate::settings::agent_tab::open_terminal(&[
                    "uvx",
                    "--from",
                    "huggingface_hub",
                    "hf",
                    "auth",
                    "login",
                ]);
            }
        });
    }
    ui.add_space(4.0);
}

pub fn stats_strip(ui: &mut Ui, stats: &[ColumnStats]) {
    egui::ScrollArea::horizontal()
        .id_salt("column-stats")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for column in stats {
                    kit::card(false).show(ui, |ui| {
                        ui.set_width(150.0);
                        ui.label(RichText::new(&column.name).font(theme::semibold(12.5)));
                        ui.label(
                            kit::muted(format!(
                                "{} · {} missing · {} distinct",
                                column.kind,
                                column.missing,
                                distinct_text(column.distinct)
                            ))
                            .size(11.0),
                        );
                        if let (Some(min), Some(max), Some(mean)) =
                            (column.min, column.max, column.mean)
                        {
                            ui.label(
                                kit::mono(format!("{min:.3} … {max:.3}, μ {mean:.3}")).size(10.5),
                            );
                        }
                    });
                }
            });
        });
}

pub fn distinct_text(count: usize) -> String {
    if count >= 1000 {
        "1000+".to_string()
    } else {
        count.to_string()
    }
}

pub fn rows_table(ui: &mut Ui, table: &Table, page: usize) {
    let start = page * PAGE;
    let rows = &table.rows[start.min(table.rows.len())..(start + PAGE).min(table.rows.len())];
    egui::ScrollArea::horizontal()
        .id_salt("rows")
        .show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .column(Column::exact(48.0))
                .columns(
                    Column::initial(140.0)
                        .at_least(60.0)
                        .clip(true)
                        .resizable(true),
                    table.columns.len(),
                )
                .max_scroll_height(380.0)
                .header(22.0, |mut header| {
                    header.col(|ui| {
                        ui.label(kit::muted("#"));
                    });
                    for column in &table.columns {
                        header.col(|ui| {
                            ui.label(RichText::new(column).font(theme::semibold(12.0)));
                        });
                    }
                })
                .body(|body| {
                    body.rows(20.0, rows.len(), |mut row| {
                        let index = row.index();
                        row.col(|ui| {
                            ui.label(kit::muted((start + index + 1).to_string()).size(11.0));
                        });
                        for value in &rows[index] {
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(value).size(12.0)).truncate(),
                                );
                            });
                        }
                    });
                });
        });
}

pub fn pulled(ui: &mut Ui, root: &Path) {
    match sources::registered(root) {
        Ok(items) if items.is_empty() => {
            ui.label(kit::muted("Nothing pulled yet. Search Hugging Face or Kaggle, or ask the agent to run `rlab data pull`."));
        }
        Ok(items) => {
            for item in items {
                kit::card(false).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let icon = if item.asset == Asset::Model {
                            icons::BRAIN
                        } else {
                            icons::DATABASE
                        };
                        kit::icon_chip(ui, icon, theme::ACCENT, 26.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&item.source).font(theme::semibold(13.0)));
                            ui.label(kit::mono(format!(
                                "{}  @ {}",
                                item.path,
                                item.revision.as_deref().unwrap_or("?")
                            )));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (text, color) = match &item.license {
                                Some(license) => (license.as_str(), theme::SUCCESS),
                                None => ("licence unknown", theme::WARNING),
                            };
                            kit::pill(ui, icons::KEY, text, color);
                        });
                    });
                });
                ui.add_space(4.0);
            }
        }
        Err(err) => {
            ui.label(RichText::new(err.to_string()).color(theme::DANGER));
        }
    }
}

pub fn human_size(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", units[unit])
}
