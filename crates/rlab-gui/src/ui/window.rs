//! Floating tool windows (Git, Data & models, Playbooks, Settings) share one frame:
//! the same open and close behaviour and look. Each window supplies its title, size
//! and body.

use std::path::Path;

use egui::Ui;

pub trait ToolWindow {
    fn title(&self) -> String;

    fn default_size(&self) -> [f32; 2] {
        [960.0, 640.0]
    }

    /// Whether the window is open; the frame closes it by clearing this.
    fn open_flag(&mut self) -> &mut bool;

    /// Work done each frame before drawing, e.g. loading data or collecting results
    /// from background threads.
    fn prepare(&mut self, _root: &Path) {}

    /// Called on frames while the window is closed, e.g. to reload on next open.
    fn closed(&mut self) {}

    fn body(&mut self, ui: &mut Ui, root: &Path);

    fn show(&mut self, ctx: &egui::Context, root: &Path) {
        if !*self.open_flag() {
            self.closed();
            return;
        }
        self.prepare(root);
        let mut open = true;
        egui::Window::new(self.title())
            .open(&mut open)
            .default_size(self.default_size())
            .show(ctx, |ui| self.body(ui, root));
        if !open {
            *self.open_flag() = false;
        }
    }
}
