//! rlab studio: a visual, traceable view of AI-research work driven by coding agents.

mod agent_actions;
mod agent_panel;
mod agent_settings;
mod api_key;
mod app;
mod board;
mod checks;
mod composer;
mod data_view;
mod data_window;
mod deck_panel;
mod dialogs;
mod flow_canvas;
mod git_panel;
mod icons;
mod inspector;
mod kit;
mod limit_modal;
mod limit_panel;
mod live;
mod monitor;
mod new_card;
mod playbook_editor;
mod projects;
mod request_forms;
mod runs_panel;
mod state;
mod summaries;
mod theme;
mod timeline;
mod top_bar;
mod widgets;

use std::path::PathBuf;

fn main() -> eframe::Result {
    // A project given on the command line; otherwise the last project opened, or the
    // current folder (which shows the welcome screen if it is not a project).
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| projects::recent().into_iter().next())
        .unwrap_or_else(|| PathBuf::from("."));
    if projects::is_project(&root)
        && let Err(err) = projects::remember(&root)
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
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::StudioApp::new(studio)))
        }),
    )
}
