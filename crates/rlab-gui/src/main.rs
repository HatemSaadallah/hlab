//! rlab studio: a visual, traceable view of AI-research work driven by coding agents.

mod agent_actions;
mod agent_panel;
mod api_key;
mod app;
mod board;
mod checks;
mod dialogs;
mod flow_canvas;
mod inspector;
mod limit_panel;
mod live;
mod monitor;
mod request_forms;
mod runs_panel;
mod state;
mod summaries;
mod theme;
mod timeline;
mod widgets;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let root = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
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
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(app::StudioApp::new(studio)))
        }),
    )
}
