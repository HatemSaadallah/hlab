//! Project and card creation forms.
use std::path::PathBuf;

use gpui_kit::component::{
    button::*,
    input::{Input, InputState, Textarea, TextareaState},
    *,
};
use gpui_kit::*;
use rlab_app::{
    agents::live::prompt_with_attachments,
    projects::{self, Request},
};

use crate::Studio;

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Closed,
    Project,
    Prompt,
}

pub(super) struct CreateForm {
    mode: Form,
    location: Entity<InputState>,
    plan_prompt: Entity<TextareaState>,
    plan_attachments: Vec<PathBuf>,
}

impl CreateForm {
    /// Show the new-project form (File > New Project).
    pub(super) fn show_new_project(&mut self) {
        self.mode = Form::Project;
    }

    /// Show the plan-from-prompt page (Workflow > New Plan from Prompt).
    pub(super) fn show_prompt(&mut self) {
        self.mode = Form::Prompt;
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            mode: Form::Closed,
            location: cx.new(|cx| InputState::new(window, cx).placeholder("Project folder path")),
            plan_prompt: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("Describe the task, goals, constraints, and any important context")
                    .rows(18)
            }),
            plan_attachments: Vec::new(),
        }
    }
}

impl Studio {
    pub(super) fn create_controls(&self, cx: &mut Context<Self>) -> Div {
        let controls = div().h_flex().gap_2();
        if self.workspace.has_project() && !self.empty_project() {
            controls.child(
                Button::new("plan-from-prompt")
                    .primary()
                    .label("Plan from prompt")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.create.mode = Form::Prompt;
                        cx.notify();
                    })),
            )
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
                        .on_click(cx.listener(|_, _, window, cx| {
                            crate::pickers::pick(
                                window,
                                cx,
                                crate::pickers::Pick::Folder,
                                "Choose folder",
                                |studio, mut folders, window, cx| {
                                    let Some(folder) = folders.pop() else {
                                        return;
                                    };
                                    studio.create.location.update(cx, |input, cx| {
                                        input.set_value(folder.display().to_string(), window, cx)
                                    });
                                },
                            );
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
            Form::Prompt => div(),
        }
    }

    pub(super) fn plan_tab(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut header = div()
            .h_flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(div().text_xl().child("Plan from prompt"))
                    .child(
                        div().text_sm().child(
                            "Describe the goal once. rlab will draft major steps and substeps for your review.",
                        ),
                    ),
            );
        if !self.empty_project() {
            header = header.child(self.form_button(Form::Closed, "Cancel", cx));
        }
        let mut page = div()
            .id("plan-tab")
            .v_flex()
            .flex_1()
            .min_h_0()
            .gap_4()
            .p_6()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Textarea::new(&self.create.plan_prompt)),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(self.attach_plan_files_button(cx))
                    .child(
                        div()
                            .text_sm()
                            .child("Files and images are passed to the planner as local paths."),
                    ),
            );
        if !self.create.plan_attachments.is_empty() {
            page = page.child(self.plan_attachment_list(cx));
        }
        page.child(
            div()
                .h_flex()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .child("No work starts until you approve the proposed workflow."),
                )
                .child(
                    Button::new("generate-plan")
                        .primary()
                        .label("Generate plan")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.create_plan(window, cx);
                        })),
                ),
        )
    }

    fn attach_plan_files_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("attach-plan-files")
            .label("Attach files")
            .on_click(cx.listener(|_, _, window, cx| {
                crate::pickers::pick(
                    window,
                    cx,
                    crate::pickers::Pick::Files,
                    "Attach",
                    |studio, paths, _, _| {
                        for path in paths {
                            if !studio.create.plan_attachments.contains(&path) {
                                studio.create.plan_attachments.push(path);
                            }
                        }
                    },
                );
            }))
    }

    fn plan_attachment_list(&self, cx: &mut Context<Self>) -> Div {
        let mut list = div().h_flex().flex_wrap().gap_1();
        for (index, path) in self.create.plan_attachments.iter().enumerate() {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into(),
            );
            let kind = if crate::agent::is_image(path) {
                "Image"
            } else {
                "File"
            };
            list = list.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(cx.theme().muted)
                    .child(format!("{kind}: {name}"))
                    .child(
                        Button::new(SharedString::from(format!(
                            "remove-plan-attachment-{index}"
                        )))
                        .label("Remove")
                        .on_click(cx.listener(
                            move |studio, _, _, cx| {
                                if index < studio.create.plan_attachments.len() {
                                    studio.create.plan_attachments.remove(index);
                                }
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        list
    }

    pub(super) fn prompt_tab_open(&self) -> bool {
        self.create.mode == Form::Prompt
    }

    pub(super) fn empty_project(&self) -> bool {
        self.workspace
            .project
            .as_ref()
            .is_some_and(|project| project.cards.is_empty())
            && self.workspace.workflow.is_none()
    }

    fn create_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.create.plan_prompt.read(cx).value();
        if text.trim().is_empty() && self.create.plan_attachments.is_empty() {
            self.workspace.error = Some("Enter a prompt for the plan.".to_string());
            cx.notify();
            return;
        }
        let prompt = prompt_with_attachments(&text, &self.create.plan_attachments);
        if self.workspace.create_plan(&prompt) {
            self.create = CreateForm::new(window, cx);
        }
        cx.notify();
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
                self.create.mode = Form::Prompt;
                self.composer
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        cx.notify();
    }
}
