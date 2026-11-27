//! Desktop project board, playbook and agent conversation.
mod agent;
mod appearance;
mod create;
mod inspect;
mod limit;
mod pickers;
mod settings;
mod tray;

use gpui_kit::{
    component::{
        button::*,
        input::{InputEvent, InputState},
        *,
    },
    *,
};
use rlab_app::{projects, workspace::Workspace};
use std::{path::PathBuf, sync::Arc};

use appearance::Appearance;
use create::CreateForm;
use inspect::Inspector;
use limit::LimitForm;
use settings::SettingsPanel;

gpui_kit::actions!(rlab_studio, [IncreaseFont, DecreaseFont, ResetFont]);

struct Studio {
    workspace: Workspace,
    composer: Entity<InputState>,
    attachments: Vec<PathBuf>,
    appearance: Appearance,
    create: CreateForm,
    settings: SettingsPanel,
    inspector: Inspector,
    limit: LimitForm,
    tray_icon: Option<tray_icon::TrayIcon>,
    chat_scroll: ScrollHandle,
    /// Chat length when last drawn, to follow new messages.
    chat_seen: (Option<String>, usize),
}

impl Studio {
    fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if cx.platform_info().is_mac() {
            cx.bind_keys([
                KeyBinding::new("cmd-=", IncreaseFont, None),
                KeyBinding::new("cmd-shift-=", IncreaseFont, None),
                KeyBinding::new("cmd--", DecreaseFont, None),
                KeyBinding::new("cmd-0", ResetFont, None),
            ]);
        } else {
            cx.bind_keys([
                KeyBinding::new("ctrl-=", IncreaseFont, None),
                KeyBinding::new("ctrl-shift-=", IncreaseFont, None),
                KeyBinding::new("ctrl--", DecreaseFont, None),
                KeyBinding::new("ctrl-0", ResetFont, None),
            ]);
        }
        let (wake, updates) = async_channel::bounded(1);
        let workspace = Workspace::open(
            &root,
            Arc::new(move || {
                let _ = wake.try_send(());
            }),
        );
        cx.spawn(async move |this, cx| {
            while updates.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        let composer = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Message, paste a link, or attach files")
        });
        cx.subscribe_in(&composer, window, |studio, _, event, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                studio.submit_composer(window, cx);
            }
        })
        .detach();
        Self {
            workspace,
            composer,
            attachments: Vec::new(),
            appearance: Appearance::load(window, cx),
            create: CreateForm::new(window, cx),
            settings: SettingsPanel::new(window, cx),
            inspector: Inspector::default(),
            limit: LimitForm::new(window, cx),
            tray_icon: None,
            chat_scroll: ScrollHandle::new(),
            chat_seen: (None, 0),
        }
    }

    fn board(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut board = div()
            .id("board")
            .overflow_y_scroll()
            .w(px(270.))
            .flex_shrink_0()
            .v_flex()
            .p_4()
            .gap_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(div().text_lg().child("Workflow"));
        let Some(project) = &self.workspace.project else {
            return board;
        };
        let theme = cx.theme();
        let (accent, muted, primary, subtle) = (
            theme.accent,
            theme.muted,
            theme.primary,
            theme.muted_foreground,
        );
        if let Some(workflow) = &self.workspace.workflow {
            board = board
                .child(div().text_sm().child(workflow.proposal.title.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(subtle)
                        .child(workflow.proposal.summary.clone()),
                );
            for phase in &workflow.proposal.major_steps {
                board = board.child(
                    div()
                        .pt_2()
                        .text_sm()
                        .text_color(primary)
                        .child(phase.title.clone()),
                );
                for step in &phase.substeps {
                    let Some(id) = workflow.task_of(&step.id) else {
                        continue;
                    };
                    let Some(card) = project.card(id) else {
                        continue;
                    };
                    let id = id.to_string();
                    let selected = self.workspace.selection.card.as_ref() == Some(&id);
                    let waiting = card.meta.status != rlab_core::types::Status::Done
                        && !workflow.waiting_on(project, &step.id).is_empty();
                    let state = if waiting {
                        "Waiting"
                    } else {
                        match card.meta.status {
                            rlab_core::types::Status::Plan => "Ready",
                            rlab_core::types::Status::Implement => "In progress",
                            rlab_core::types::Status::Check => "Checking",
                            rlab_core::types::Status::Done => "Done",
                            other => other.name(),
                        }
                    };
                    board = board.child(
                        div()
                            .id(SharedString::from(format!("substep-{id}")))
                            .cursor_pointer()
                            .rounded_md()
                            .p_2()
                            .bg(if selected { accent } else { muted })
                            .child(step.title.clone())
                            .child(div().text_xs().text_color(subtle).child(state))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.workspace.select_card(&id);
                                this.composer
                                    .update(cx, |input, cx| input.set_value("", window, cx));
                                cx.notify();
                            })),
                    );
                }
            }
        } else {
            board = board.child(
                div()
                    .text_sm()
                    .text_color(subtle)
                    .child("Start with one prompt to create a workflow."),
            );
        }
        for card in project.cards.iter().filter(|card| {
            if rlab_core::project::plan::is_planner(card) {
                return true;
            }
            card.meta.parent.is_none()
                && self
                    .workspace
                    .workflow
                    .as_ref()
                    .is_none_or(|workflow| card.meta.id != workflow.id)
        }) {
            let id = card.meta.id.clone();
            let selected = self.workspace.selection.card.as_ref() == Some(&id);
            let label = if rlab_core::project::plan::is_planner(card) {
                "Planning"
            } else {
                "Prior task"
            };
            board = board.child(
                div()
                    .id(SharedString::from(format!("task-{id}")))
                    .cursor_pointer()
                    .rounded_md()
                    .p_2()
                    .bg(if selected { accent } else { muted })
                    .child(div().text_xs().text_color(primary).child(label))
                    .child(card.meta.title.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.workspace.select_card(&id);
                        this.composer
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        cx.notify();
                    })),
            );
        }
        board
    }

    fn playbook(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut pane = div()
            .id("playbook")
            .overflow_y_scroll()
            .v_flex()
            .min_w_0()
            .flex_1()
            .p_5()
            .gap_2();
        let Some(view) = &self.workspace.view else {
            return pane.child("Open a research project and select a card to view its playbook.");
        };
        let is_planning = self
            .workspace
            .project
            .as_ref()
            .and_then(|project| project.card(&view.card_id))
            .is_some_and(rlab_core::project::plan::is_planner);
        if is_planning {
            pane = pane
                .child(div().text_xl().child("Planning"))
                .child(div().text_sm().child(view.card_id.clone()));
            let Some(draft) = &self.workspace.plan_draft else {
                return pane.child(
                    "The planner has not submitted a workflow yet. Start planning or send more context in chat.",
                );
            };
            let proposal = &draft.proposal;
            let revision = draft.revision.clone();
            pane = pane
                .child(div().text_lg().child(proposal.title.clone()))
                .child(proposal.summary.clone());
            for phase in &proposal.major_steps {
                pane = pane
                    .child(div().pt_2().text_lg().child(phase.title.clone()))
                    .child(div().text_sm().child(phase.summary.clone()));
                for step in &phase.substeps {
                    let dependency = if step.depends_on.is_empty() {
                        "Independent; can run concurrently".to_string()
                    } else {
                        let names = step
                            .depends_on
                            .iter()
                            .map(|id| {
                                proposal
                                    .substeps()
                                    .find(|(_, candidate)| &candidate.id == id)
                                    .map_or(id.as_str(), |(_, candidate)| candidate.title.as_str())
                            })
                            .collect::<Vec<_>>();
                        format!("After: {}", names.join(", "))
                    };
                    pane = pane.child(
                        div()
                            .rounded_md()
                            .p_3()
                            .bg(cx.theme().muted)
                            .child(format!("{} · {:?}", step.title, step.kind))
                            .child(div().text_sm().child(step.summary.clone()))
                            .child(div().text_xs().child(dependency)),
                    );
                }
            }
            let card_id = view.card_id.clone();
            return pane
                .child(
                    div()
                        .text_sm()
                        .child("Request changes in the planner chat, or approve to start work."),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .child(
                            Button::new("approve-workflow")
                                .primary()
                                .label("Approve workflow & start")
                                .on_click(cx.listener({
                                    let card_id = card_id.clone();
                                    move |studio, _, _, cx| {
                                        studio.workspace.approve_plan(&card_id, &revision);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            Button::new("discard-plan")
                                .ghost()
                                .label("Discard plan")
                                .on_click(cx.listener(move |studio, _, _, cx| {
                                    studio.workspace.discard_plan(&card_id);
                                    cx.notify();
                                })),
                        ),
                );
        }
        pane = pane
            .child(div().text_xl().child("Workflow & substeps"))
            .child(div().text_sm().child(view.card_id.clone()));
        if let Some(workflow) = self
            .workspace
            .workflow
            .as_ref()
            .filter(|workflow| workflow.tasks.values().any(|id| id == &view.card_id))
        {
            pane = pane.child(div().text_lg().child(workflow.proposal.title.clone()));
            for phase in &workflow.proposal.major_steps {
                pane = pane
                    .child(div().pt_2().text_lg().child(phase.title.clone()))
                    .child(div().text_sm().child(phase.summary.clone()));
                for step in &phase.substeps {
                    let Some(card_id) = workflow.task_of(&step.id) else {
                        continue;
                    };
                    let card_id = card_id.to_string();
                    let selected = card_id == view.card_id;
                    let dependency = if step.depends_on.is_empty() {
                        "No prerequisites".to_string()
                    } else {
                        let names = step
                            .depends_on
                            .iter()
                            .map(|id| {
                                workflow
                                    .proposal
                                    .substeps()
                                    .find(|(_, candidate)| &candidate.id == id)
                                    .map_or(id.as_str(), |(_, candidate)| candidate.title.as_str())
                            })
                            .collect::<Vec<_>>();
                        format!("After: {}", names.join(", "))
                    };
                    let theme = cx.theme();
                    pane = pane.child(
                        div()
                            .id(SharedString::from(format!("workflow-step-{}", step.id)))
                            .cursor_pointer()
                            .rounded_md()
                            .px_3()
                            .py_2()
                            .bg(if selected { theme.accent } else { theme.muted })
                            .child(step.title.clone())
                            .child(div().text_xs().child(dependency))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace.select_card(&card_id);
                                cx.notify();
                            })),
                    );
                }
            }
        }
        for node in &view.nodes {
            let step = node.step_id.clone();
            let selected = self.workspace.selection.step.as_ref() == Some(&step);
            let theme = cx.theme();
            let (accent, muted, primary) = (theme.accent, theme.muted, theme.primary);
            pane = pane.child(
                div()
                    .id(SharedString::from(format!("step-{step}")))
                    .h_flex()
                    .justify_between()
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .bg(if selected { accent } else { muted })
                    .cursor_pointer()
                    .child(node.title.clone())
                    .child(
                        div()
                            .text_sm()
                            .text_color(primary)
                            .child(format!("{:?}", node.state)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace.selection.step = Some(step.clone());
                        cx.notify();
                    })),
            );
            if selected {
                if node.events.is_empty() {
                    pane = pane.child(div().pl_3().text_sm().child("No recorded events"));
                }
                for &index in &node.events {
                    pane = pane.child(div().pl_3().text_sm().child(view.trace[index].label()));
                }
            }
        }
        pane
    }
}

impl Studio {
    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (sidebar, border, primary, muted) = (
            theme.sidebar,
            theme.border,
            theme.primary,
            theme.muted_foreground,
        );
        let mut status = Vec::new();
        let agents = &self.workspace.agents;
        if agents.running_count() > 0 {
            status.push(format!("{} agent(s) running", agents.running_count()));
        }
        if !agents.queue.is_empty() {
            status.push(format!("{} queued", agents.queue.len()));
        }
        if agents.waiting_count() > 0 {
            status.push(format!("{} waiting for you", agents.waiting_count()));
        }
        if self.workspace.checks.running_count() > 0 {
            status.push(format!(
                "{} check(s) running",
                self.workspace.checks.running_count()
            ));
        }
        if agents.limit_reached() {
            status.push("Usage limit reached".into());
        }
        if let Some(gpu) = self.workspace.monitor.as_ref().and_then(|m| m.gpu.as_ref()) {
            status.push(format!(
                "GPU {:.0}% · {:.1}/{:.1} GiB",
                gpu.util_percent,
                gpu.mem_used_mib / 1024.0,
                gpu.mem_total_mib / 1024.0
            ));
        }
        let project_name = match projects::display_name(&self.workspace.root) {
            Ok(name) => name,
            Err(error) => {
                status.push(format!("Project name: {error}"));
                projects::folder_name(&self.workspace.root)
            }
        };
        div()
            .h_flex()
            .items_center()
            .gap_3()
            .px(self.appearance.padding())
            .py_2()
            .bg(sidebar)
            .border_b_1()
            .border_color(border)
            .child(div().text_lg().text_color(primary).child("rlab"))
            .child(project_name)
            .child(
                Button::new("open")
                    .label("Open project")
                    .on_click(cx.listener(|_, _, window, cx| {
                        pickers::pick(
                            window,
                            cx,
                            pickers::Pick::Folder,
                            "Open project",
                            |studio, mut folders, window, cx| {
                                let Some(folder) = folders.pop() else {
                                    return;
                                };
                                studio.workspace.handle(projects::request_for(folder));
                                studio
                                    .composer
                                    .update(cx, |input, cx| input.set_value("", window, cx));
                            },
                        );
                    })),
            )
            .child(self.create_controls(cx))
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(muted)
                    .text_right()
                    .child(status.join("  ·  ")),
            )
            .child({
                Button::new("settings")
                    .label("Settings")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let root = this.workspace.root.clone();
                        this.settings.open(&root, window, cx);
                        cx.notify();
                    }))
            })
            .child(
                Button::new("close-app")
                    .label("×")
                    .tooltip(if self.tray_icon.is_some() {
                        "Minimize to tray"
                    } else {
                        "Quit rlab"
                    })
                    .on_click(cx.listener(|studio, _, window, cx| {
                        if studio.tray_icon.is_some() {
                            window.minimize_window();
                        } else {
                            cx.quit();
                        }
                    })),
            )
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.workspace.tick();
        self.appearance.layout(window);
        let theme = cx.theme();
        let (background, foreground, danger) = (theme.background, theme.foreground, theme.danger);
        let top_bar = self.top_bar(cx);
        let form = self.create_form(cx);
        let body = if self.workspace.project.is_none() {
            div()
                .flex_1()
                .min_h_0()
                .p(self.appearance.padding())
                .child(
                    "No research project here. Open one, or create a new project from the top bar.",
                )
                .into_any_element()
        } else if self.prompt_tab_open() || self.empty_project() {
            self.plan_tab(cx).into_any_element()
        } else {
            let board = self.board(cx);
            let inspector = self.inspector_panel(cx);
            let agent = self.agent_panel(cx);
            div()
                .h_flex()
                .items_stretch()
                .min_h_0()
                .flex_1()
                .child(board)
                .child(inspector)
                .child(agent)
                .into_any_element()
        };
        let mut layout = div()
            .size_full()
            .v_flex()
            .bg(background)
            .text_color(foreground)
            .on_action(cx.listener(|this, _: &IncreaseFont, _, cx| {
                this.appearance.adjust_font(1, cx);
            }))
            .on_action(cx.listener(|this, _: &DecreaseFont, _, cx| {
                this.appearance.adjust_font(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &ResetFont, _, cx| {
                this.appearance.reset_font(cx);
            }))
            .child(top_bar)
            .child(form)
            .child(body)
            .child(self.settings_dialog(window, cx));
        if let Some(error) = self.workspace.error.clone() {
            layout =
                layout.child(
                    div()
                        .h_flex()
                        .gap_2()
                        .p_2()
                        .text_color(danger)
                        .child(div().flex_1().child(error))
                        .child(Button::new("dismiss-error").label("Dismiss").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.workspace.error = None;
                                cx.notify();
                            }),
                        )),
                );
        }
        layout
    }
}

fn main() {
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| projects::recent().into_iter().next())
        .unwrap_or_else(|| PathBuf::from("."));
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let (window_handle, studio) =
                gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                    cx.new(|cx| Studio::new(root, window, cx))
                })
                .expect("failed to open studio window");
            let (tray_actions, actions) = async_channel::bounded(16);
            match tray::create(tray_actions) {
                Ok(icon) => {
                    studio.update(cx, |studio, cx| {
                        studio.tray_icon = Some(icon);
                        cx.notify();
                    });
                }
                Err(error) => {
                    studio.update(cx, |studio, cx| {
                        studio.workspace.error = Some(format!(
                            "Tray icon unavailable; closing will quit rlab: {error}"
                        ));
                        cx.notify();
                    });
                }
            }
            cx.spawn(async move |cx| {
                while let Ok(action) = actions.recv().await {
                    match action {
                        tray::TrayAction::Show => {
                            if let Err(error) = cx.update_window(window_handle, |_, window, _| {
                                window.activate_window();
                            }) {
                                eprintln!("Could not activate rlab from tray: {error}");
                            }
                        }
                        tray::TrayAction::Quit => cx.update(|cx| cx.quit()),
                    }
                }
            })
            .detach();
        });
}
