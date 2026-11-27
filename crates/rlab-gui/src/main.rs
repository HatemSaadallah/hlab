//! rlab studio: a visual, traceable view of AI-research work driven by coding agents.

mod agent;
mod app;
mod data;
mod deck;
mod flow;
mod git;
mod review;
mod runs;
mod settings;
mod state;
mod ui;
mod workspace;

use std::path::PathBuf;

fn main() -> eframe::Result {
    // A project given on the command line; otherwise the last project opened, or the
    // current folder (which shows the welcome screen if it is not a project).
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| workspace::projects::recent().into_iter().next())
        .unwrap_or_else(|| PathBuf::from("."));
    if workspace::projects::is_project(&root)
        && let Err(err) = workspace::projects::remember(&root)
    {
        eprintln!("rlab-gui: could not save the recent projects list: {err}");
    }
    let studio = state::Studio::open(&root);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rlab studio")
            .with_inner_size([1500.0, 950.0]),
        ..Default::default()
    };
    eframe::run_native(
        "rlab studio",
        options,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::StudioApp::new(studio)))
        }),
    )
}
