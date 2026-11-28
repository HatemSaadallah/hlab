//! Quick-edit popovers opened by clicking Work, Lead, or Checker in the footer status
//! bar: backend, model, effort, permissions or independent checks. Each says what it
//! changes (this substep, the project default, the lead) and saves before it applies.

mod checker;
mod eta;
mod lead;
mod work;

use std::rc::Rc;

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{AgentBackend, Model};

use crate::Studio;
use crate::status_bar::FooterMenu;

const CODEX_MODELS: [(&str, &str); 2] = [("", "Account default"), ("gpt-6.1-sol", "gpt-6.1-sol")];
const AGY_MODELS: [(&str, &str); 5] = [
    ("", "Default"),
    ("gemini-4-neon-high", "Gemini 4 Neon"),
    ("gemini-4-carbon-high", "Gemini 4 Carbon"),
    ("gemini-3.8-flash-high", "Gemini 3.8 Flash"),
    ("claude-opus-5-5-high", "Claude Opus 5.5"),
];

/// What a model button or the Apply button does with the chosen model id.
type PickModel = Rc<dyn Fn(&mut Studio, &str, &mut Context<Studio>)>;

/// What a backend button does with the chosen backend.
type PickBackend = Rc<dyn Fn(&mut Studio, AgentBackend, &mut Window, &mut Context<Studio>)>;

/// The preset models offered for `backend`, as (id, label); blank means the default.
fn model_presets(backend: AgentBackend) -> Vec<(String, String)> {
    let pairs = |list: &[(&str, &str)]| {
        list.iter()
            .map(|(id, label)| (id.to_string(), label.to_string()))
            .collect()
    };
    match backend {
        AgentBackend::Claude => Model::CHOICES
            .iter()
            .map(|model| (model.as_str().to_string(), model.label().to_string()))
            .collect(),
        AgentBackend::Codex => pairs(&CODEX_MODELS),
        AgentBackend::Agy => pairs(&AGY_MODELS),
    }
}

impl Studio {
    pub(crate) fn toggle_footer_menu(
        &mut self,
        menu: FooterMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.status_bar.open == Some(menu) {
            self.status_bar.open = None;
            cx.notify();
            return;
        }
        self.reload_status_bar();
        self.status_bar.open = Some(menu);
        self.reset_model_input(window, cx);
        cx.notify();
    }

    /// Show the open menu's current model in the custom-model field.
    fn reset_model_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = match self.status_bar.open {
            Some(FooterMenu::Work) => self.work_model_value(),
            Some(FooterMenu::Lead) => self.lead_model_value(),
            Some(FooterMenu::Checker) => self
                .status_bar
                .checker
                .project_model
                .clone()
                .unwrap_or_default(),
            Some(FooterMenu::Eta) | None => return,
        };
        self.status_bar
            .model_input
            .update(cx, |state, cx| state.set_value(current, window, cx));
    }

    pub fn footer_popover(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let menu = self.status_bar.open?;
        let muted = cx.theme().muted_foreground;
        // Roughly above each footer button; the ETA chip comes first.
        let (title, left_offset, body) = match menu {
            FooterMenu::Work => ("Work agents", px(200.), self.work_popover(muted, cx)),
            FooterMenu::Lead => ("Project lead", px(450.), self.lead_popover(muted, cx)),
            FooterMenu::Checker => (
                "Independent checker",
                px(610.),
                self.checker_popover(muted, cx),
            ),
            // The ETA chip opens the footer, at its left end.
            FooterMenu::Eta => ("Workflow ETA", px(12.), self.eta_popover(muted, cx)),
        };
        let card = self.popover_card(title, body, cx);
        Some(
            div()
                .id("footer-popover-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|studio, _, _, cx| {
                        studio.status_bar.open = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(34.))
                        .left(left_offset)
                        .child(card),
                ),
        )
    }

    fn popover_card(
        &self,
        title: &'static str,
        body: Div,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let close = Button::new("footer-popover-close")
            .ghost()
            .small()
            .label("Close")
            .on_click(cx.listener(|studio, _, _, cx| {
                studio.status_bar.open = None;
                cx.notify();
            }));
        div()
            .id("footer-popover-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .v_flex()
            .gap_3()
            .w(px(440.))
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .shadow_lg()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .child(div().flex_1().text_sm().font_semibold().child(title))
                    .child(close),
            )
            .child(body)
    }

    /// Preset model buttons plus a custom model field; `pick` gets the chosen id.
    fn model_picker(
        &self,
        scope: &'static str,
        presets: Vec<(String, String)>,
        current: &str,
        pick: PickModel,
        cx: &mut Context<Self>,
    ) -> Div {
        let buttons = self.model_buttons(scope, presets, current, pick.clone(), cx);
        let apply = Button::new(SharedString::from(format!("f-{scope}-apply")))
            .small()
            .primary()
            .label("Apply")
            .on_click(cx.listener(move |studio, _, _, cx| {
                let input = studio.status_bar.model_input.read(cx);
                let typed = input.value().trim().to_string();
                pick(studio, &typed, cx);
            }));
        let input = div()
            .flex_1()
            .child(Input::new(&self.status_bar.model_input));
        div()
            .v_flex()
            .gap_2()
            .child(buttons)
            .child(div().h_flex().gap_2().child(input).child(apply))
    }

    fn model_buttons(
        &self,
        scope: &'static str,
        presets: Vec<(String, String)>,
        current: &str,
        pick: PickModel,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut buttons = div().h_flex().gap_1().flex_wrap();
        for (id, label) in presets {
            let button = Button::new(SharedString::from(format!("f-{scope}-m-{label}")))
                .small()
                .label(label);
            let button = if id == current {
                button.primary()
            } else {
                button
            };
            let pick = pick.clone();
            buttons = buttons.child(button.on_click(cx.listener(move |studio, _, window, cx| {
                studio
                    .status_bar
                    .model_input
                    .update(cx, |state, cx| state.set_value(id.clone(), window, cx));
                pick(studio, &id, cx);
            })));
        }
        buttons
    }

    /// A row of backend buttons; `pick` gets the chosen backend.
    fn backend_buttons(
        &self,
        scope: &'static str,
        selected: AgentBackend,
        pick: PickBackend,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div().h_flex().gap_1().flex_wrap();
        for backend in AgentBackend::ALL {
            let id = format!("f-{scope}-b-{}", backend.as_str());
            let button = Button::new(SharedString::from(id))
                .small()
                .label(backend.label());
            let button = if backend == selected {
                button.primary()
            } else {
                button
            };
            let pick = pick.clone();
            row = row.child(button.on_click(cx.listener(move |studio, _, window, cx| {
                pick(studio, backend, window, cx);
            })));
        }
        row
    }

    /// The project's agent settings for an edit, or `None` with the error shown:
    /// saving defaults over a file rlab cannot read would wipe the researcher's settings.
    fn agent_settings_for_edit(&mut self) -> Option<AgentSettings> {
        match settings::load(&self.workspace.root) {
            Ok(agents) => Some(agents),
            Err(err) => {
                self.workspace.error = Some(format!("Cannot change the settings: {err}"));
                None
            }
        }
    }

    /// Change and save the shared `[agents]` settings.
    fn save_work_settings(
        &mut self,
        edit: impl FnOnce(&mut AgentSettings),
        cx: &mut Context<Self>,
    ) {
        let Some(mut shared) = self.agent_settings_for_edit() else {
            cx.notify();
            return;
        };
        edit(&mut shared);
        if let Err(err) = settings::save_agents(&self.workspace.root, &shared) {
            self.workspace.error = Some(err.to_string());
        }
        self.reload_status_bar();
        cx.notify();
    }
}

fn section(label: &'static str, muted: Hsla) -> Div {
    div().text_xs().text_color(muted).child(label)
}
