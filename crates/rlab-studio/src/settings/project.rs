//! The Project tab: the project's display name and its complete `rlab.toml`.

use gpui_kit::{
    component::{
        button::*,
        input::{Input, Textarea},
        *,
    },
    *,
};
use rlab_core::project::layout;

use super::{SettingsPanel, read_optional};
use crate::Studio;

impl SettingsPanel {
    pub(super) fn load_project_name(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let name = match self.project_root.as_deref() {
            Some(root) => match rlab_core::project::settings::project_name(root) {
                Ok(name) => name.unwrap_or_else(|| rlab_app::projects::folder_name(root)),
                Err(error) => {
                    self.message = Some((error.to_string(), true));
                    rlab_app::projects::folder_name(root)
                }
            },
            None => String::new(),
        };
        self.project_name.update(cx, |state, cx| {
            state.set_value(name, window, cx);
        });
    }

    pub(super) fn project_tab(&self, cx: &mut Context<Studio>) -> Stateful<Div> {
        let Some(root) = self.project_root.as_ref() else {
            return div()
                .id("settings-project")
                .p_4()
                .child("Open a research project to edit project settings.");
        };
        div()
            .id("settings-project")
            .v_flex()
            .gap_3()
            .p_4()
            .overflow_y_scroll()
            .child(div().text_sm().child(
                layout::config_path(root).display().to_string(),
            ))
            .child(div().text_sm().child("Project display name (folder unchanged)"))
            .child(Input::new(&self.project_name))
            .child(
                Button::new("save-project-name")
                    .label("Save project name")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_project_name(window, cx);
                    })),
            )
            .child(div().text_sm().child(
                "Edit the complete project config, including [check], [rules], and other project tables.",
            ))
            .child(Textarea::new(&self.project_toml))
            .child(
                Button::new("save-project-settings")
                    .primary()
                    .label("Save project config")
                    .on_click(cx.listener(|studio, _, window, cx| {
                        studio.settings.save_project_config(window, cx);
                    })),
            )
    }

    /// Save the config as typed, then show what the other tabs now read from it.
    fn save_project_config(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.require_project(cx) else {
            return;
        };
        let text = self.project_toml.read(cx).value();
        if self.save_toml(&layout::config_path(&root), &text) {
            self.load_agent_settings();
            self.sync_inputs(window, cx);
            self.load_checker_settings(window, cx);
            self.load_project_name(window, cx);
        }
        cx.notify();
    }

    /// Set the name in the config on disk; a file that cannot be read is left alone.
    fn save_project_name(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        let Some(root) = self.require_project(cx) else {
            return;
        };
        let path = layout::config_path(&root);
        let name = self.project_name.read(cx).value();
        let updated = read_optional(&path)
            .and_then(|source| rlab_core::project::settings::with_project_name(&source, &name));
        let updated = match updated {
            Ok(updated) => updated,
            Err(error) => {
                self.message = Some((error, true));
                cx.notify();
                return;
            }
        };
        if self.save_toml(&path, &updated) {
            self.project_toml.update(cx, |state, cx| {
                state.set_value(updated, window, cx);
            });
            self.message = Some(("Saved project display name.".into(), false));
        }
        cx.notify();
    }
}
