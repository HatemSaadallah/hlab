//! The Compute targets tab: the project's and the researcher's own `targets.toml`.

use gpui_kit::{
    component::{button::*, input::Textarea, *},
    *,
};

use super::SettingsPanel;
use crate::Studio;

impl SettingsPanel {
    pub(super) fn targets_tab(&self, cx: &mut Context<Studio>) -> Stateful<Div> {
        let project_path = self
            .project_root
            .as_deref()
            .map(rlab_core::runs::targets::project_targets_path);
        let personal_path = rlab_core::runs::targets::targets_path();
        let mut panel = div()
            .id("settings-targets")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll();
        if let Some(path) = project_path {
            panel = panel
                .child(div().text_sm().child(path.display().to_string()))
                .child(Textarea::new(&self.project_targets))
                .child(
                    Button::new("save-project-targets")
                        .label("Save project targets")
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.settings.save_targets(true, cx);
                        })),
                );
        } else {
            panel = panel.child("Open a research project to edit project compute targets.");
        }
        if let Some(path) = personal_path {
            panel = panel
                .child(div().pt_3().text_sm().child(path.display().to_string()))
                .child(Textarea::new(&self.personal_targets))
                .child(
                    Button::new("save-personal-targets")
                        .label("Save personal targets")
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.settings.save_targets(false, cx);
                        })),
                );
        } else {
            panel = panel.child("Personal targets require HOME or XDG_CONFIG_HOME.");
        }
        panel
    }

    fn save_targets(&mut self, project: bool, cx: &mut Context<Studio>) {
        let path = if project {
            self.project_root
                .as_deref()
                .map(rlab_core::runs::targets::project_targets_path)
        } else {
            rlab_core::runs::targets::targets_path()
        };
        let Some(path) = path else {
            self.message = Some(("Could not locate the targets settings path.".into(), true));
            cx.notify();
            return;
        };
        let text = if project {
            self.project_targets.read(cx).value()
        } else {
            self.personal_targets.read(cx).value()
        };
        self.save_toml(&path, &text);
        cx.notify();
    }
}
