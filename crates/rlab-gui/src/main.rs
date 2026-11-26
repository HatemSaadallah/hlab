use std::sync::mpsc::{self, Receiver, Sender};

use egui_term::{BackendSettings, PtyEvent, TerminalBackend, TerminalView};

struct App {
    events: Receiver<(u64, PtyEvent)>,
    backend: TerminalBackend,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, sender: Sender<(u64, PtyEvent)>, events: Receiver<(u64, PtyEvent)>) -> Self {
        let settings = BackendSettings::default();
        let backend = TerminalBackend::new(0, cc.egui_ctx.clone(), sender, settings)
            .expect("failed to start terminal");
        Self { events, backend }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok((_, event)) = self.events.try_recv() {
            if let PtyEvent::Exit = event {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            let view = TerminalView::new(ui, &mut self.backend)
                .set_focus(true)
                .set_size(ui.available_size());
            ui.add(view);
        });
    }
}

fn main() -> eframe::Result {
    let (sender, events) = mpsc::channel();
    eframe::run_native(
        "rlab",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(App::new(cc, sender, events)))),
    )
}
