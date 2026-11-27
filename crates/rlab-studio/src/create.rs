//! Project and card creation forms.
use std::path::PathBuf;

use gpui_kit::component::{
    button::*,
    input::{Input, InputState},
    *,
};
use gpui_kit::*;
use rlab_app::{
    agents::AgentCommand,
    projects::{self, Request},
};
use rlab_core::project::{card::Kind, scaffold};

use crate::Studio;

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Closed,
    Project,
    Card,
}

pub(super) struct CreateForm {
    mode: Form,
    location: Entity<InputState>,
    title: Entity<InputState>,
    prompt: Entity<InputState>,
    kind: Kind,
    parent: Option<String>,
}

impl CreateForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            mode: Form::Closed,
            location: cx.new(|cx| InputState::new(window, cx).placeholder("Project folder path")),
            title: cx.new(|cx| InputState::new(window, cx).placeholder("Card title")),
            prompt: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Initial instruction for the agent (optional)")
            }),
            kind: Kind::Experiment,
            parent: None,
        }
    }
}

impl Studio {
    pub(super) fn create_controls(&self, cx: &mut Context<Self>) -> Div {
        let controls =
            div()
                .h_flex()
                .gap_2()
                .child(self.form_button(Form::Project, "New project", cx));
        if self.workspace.has_project() {
            controls.child(self.form_button(Form::Card, "New card", cx))
        } else {
            controls
        }
    }

    fn form_button(&self, mode: Form, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(label)
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.create.mode = mode;
                cx.notify();
            }))
    }

    pub(super) fn create_form(&self, cx: &mut Context<Self>) -> Div {
        match self.create.mode {
            Form::Closed => div(),
            Form::Project => div()
                .h_flex()
                .gap_2()
                .p_3()
                .child("New project")
                .child(div().flex_1().child(Input::new(&self.create.location)))
                .child(
                    Button::new("browse-location")
                        .label("Browse")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(folder) =
                                projects::pick_folder("Choose a folder for the new project")
                            {
                                this.create.location.update(cx, |input, cx| {
                                    input.set_value(folder.display().to_string(), window, cx)
                                });
                            }
                        })),
                )
                .child(
                    Button::new("save-project")
                        .primary()
                        .label("Create project")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.create_project(window, cx)),
                        ),
                )
                .child(self.form_button(Form::Closed, "Cancel", cx)),
            Form::Card => self.card_form(cx),
        }
    }

    fn create_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let location = self.create.location.read(cx).value();
        let folder = PathBuf::from(location.trim());
        if folder.as_os_str().is_empty() {
            self.workspace.error = Some("Enter the folder path for the new project.".into());
        } else if projects::is_project(&folder) {
            self.workspace.error = Some("That folder already contains a research project.".into());
        } else {
            self.workspace.handle(Request::Create(folder.clone()));
            if self.workspace.root == folder && self.workspace.has_project() {
                self.create = CreateForm::new(window, cx);
                self.create.mode = Form::Card;
                self.composer
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        cx.notify();
    }

    fn card_form(&self, cx: &mut Context<Self>) -> Div {
        let mut kinds = div().h_flex().flex_wrap().gap_1().child("Kind");
        for kind in Kind::ALL {
            let mut button = Button::new(kind.name()).label(kind.name());
            if self.create.kind == kind {
                button = button.primary();
            }
            kinds = kinds.child(button.on_click(cx.listener(move |this, _, _, cx| {
                this.create.kind = kind;
                cx.notify();
            })));
        }
        let mut form = div().v_flex().p_3().gap_2().child(kinds);
        let sweeps = self
            .workspace
            .project
            .iter()
            .flat_map(|project| &project.cards)
            .filter(|card| card.meta.kind == Kind::Sweep)
            .collect::<Vec<_>>();
        if !sweeps.is_empty() {
            let mut parents = div()
                .h_flex()
                .flex_wrap()
                .gap_1()
                .child("Parent sweep")
                .child(self.parent_button(None, cx));
            for sweep in sweeps {
                parents = parents.child(self.parent_button(Some(&sweep.meta.id), cx));
            }
            form = form.child(parents);
        }
        form.child(Input::new(&self.create.title))
            .child(Input::new(&self.create.prompt))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(self.save_card_button(false, cx))
                    .child(self.save_card_button(true, cx))
                    .child(self.form_button(Form::Closed, "Cancel", cx)),
            )
    }

    fn parent_button(&self, id: Option<&str>, cx: &mut Context<Self>) -> Button {
        let label = id.unwrap_or("None").to_owned();
        let mut button = Button::new(SharedString::from(format!("parent-{label}"))).label(label);
        if self.create.parent.as_deref() == id {
            button = button.primary();
        }
        let id = id.map(str::to_owned);
        button.on_click(cx.listener(move |this, _, _, cx| {
            this.create.parent.clone_from(&id);
            cx.notify();
        }))
    }

    fn save_card_button(&self, start: bool, cx: &mut Context<Self>) -> Button {
        let label = if start {
            "Create & start agent"
        } else {
            "Create card"
        };
        Button::new(label)
            .label(label)
            .on_click(cx.listener(move |this, _, window, cx| this.save_card(start, window, cx)))
    }

    fn save_card(&mut self, start: bool, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.create.title.read(cx).value();
        if title.trim().is_empty() {
            self.workspace.error = Some("Enter a card title.".into());
            cx.notify();
            return;
        }
        match scaffold::new_card(
            &self.workspace.root,
            self.create.kind,
            title.trim(),
            self.create.parent.as_deref(),
        ) {
            Ok(card) => {
                let prompt = self.create.prompt.read(cx).value().trim().to_owned();
                let id = &card.meta.id;
                self.workspace.reload();
                self.workspace.select_card(id);
                let draft = if start {
                    self.workspace.command(
                        id,
                        if prompt.is_empty() {
                            AgentCommand::Start
                        } else {
                            AgentCommand::StartWith(prompt)
                        },
                    );
                    String::new()
                } else {
                    prompt
                };
                self.composer
                    .update(cx, |input, cx| input.set_value(draft, window, cx));
                self.create = CreateForm::new(window, cx);
            }
            Err(err) => self.workspace.error = Some(err.to_string()),
        }
        cx.notify();
    }
}
