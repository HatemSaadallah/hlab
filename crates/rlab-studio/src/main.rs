//! Desktop project board, playbook and agent conversation.
// A GUI app: no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod accounts;
mod activity;
mod activity_menu;
mod agent;
mod appearance;
mod chat;
mod collapse;
mod compute_view;
mod create;
mod decision_log_view;
mod footer_popover;
mod git_view;
mod graph;
mod inspect;
mod limit;
mod menus;
mod pickers;
mod plan_review;
mod question_popup;
mod resume_banner;
mod settings;
mod status_bar;
mod substep_feed;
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
use settings::SettingsPanel;

gpui_kit::actions!(rlab_studio, [IncreaseFont, DecreaseFont, ResetFont]);

/// Characters of the workflow summary shown before "More".
const SUMMARY_PREVIEW: usize = 120;

/// Desktop application id; the installed `.desktop` file is named after it.
const APP_ID: &str = "rlab";

struct Studio {
    workspace: Workspace,
    composer: Entity<InputState>,
    attachments: Vec<PathBuf>,
    appearance: Appearance,
    create: CreateForm,
    settings: SettingsPanel,
    inspector: Inspector,
    review: plan_review::PlanReview,
    graph_view: graph::GraphView,
    git: git_view::GitPanel,
    log_view: decision_log_view::DecisionLogView,
    question: question_popup::QuestionPopup,
    resume: resume_banner::ResumeBanner,
    step_note: substep_feed::StepNote,
    panels: collapse::Panels,
    compute: compute_view::ComputePanel,
    /// The top bar's list of running agents and checks is open.
    activity_menu_open: bool,
    status_bar: status_bar::StatusBar,
    menu_bar: Entity<gpui_kit::component::menu::AppMenuBar>,
    /// Keeps menu actions routed to the studio when no input has focus.
    focus: FocusHandle,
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
        // Agent output wakes the studio; a one-second timer covers runs, checks and
        // snoozes, and keeps elapsed times current. Neither runs inside render.
        cx.spawn(async move |this, cx| {
            while updates.recv().await.is_ok() {
                let alive = this.update(cx, |studio, cx| {
                    studio.workspace.tick();
                    studio.refresh_status_bar();
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let alive = this.update(cx, |studio, cx| {
                    let changed = studio.workspace.tick();
                    studio.refresh_status_bar();
                    let (working, _) = studio.workspace.agents.summary();
                    if changed || working > 0 {
                        cx.notify();
                    }
                });
                if alive.is_err() {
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
        let mut studio = Self {
            workspace,
            composer,
            attachments: Vec::new(),
            appearance: Appearance::load(window, cx),
            create: CreateForm::new(window, cx),
            settings: SettingsPanel::new(window, cx),
            inspector: Inspector::default(),
            review: plan_review::PlanReview::new(window, cx),
            graph_view: graph::GraphView::default(),
            git: git_view::GitPanel::new(window, cx),
            log_view: decision_log_view::DecisionLogView::default(),
            question: question_popup::QuestionPopup::new(window, cx),
            resume: resume_banner::ResumeBanner::default(),
            step_note: substep_feed::StepNote::new(window, cx),
            panels: collapse::Panels::default(),
            compute: compute_view::ComputePanel::default(),
            activity_menu_open: false,
            status_bar: status_bar::StatusBar::new(window, cx),
            menu_bar: menus::install(cx),
            focus: cx.focus_handle(),
            tray_icon: None,
            chat_scroll: ScrollHandle::new(),
            chat_seen: (None, 0),
        };
        studio.refresh_status_bar();
        studio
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
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .child(div().flex_1().text_lg().child("Workflow"))
                    .child(self.collapse_button(
                        "Workflow",
                        collapse::Side::Left,
                        |p| p.list = true,
                        cx,
                    )),
            );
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
            let open = self.panels.summary_open;
            let full = workflow.proposal.summary.clone();
            let shown = if open || full.chars().count() <= SUMMARY_PREVIEW {
                full
            } else {
                let mut short: String = full.chars().take(SUMMARY_PREVIEW).collect();
                short.push('…');
                short
            };
            board = board
                .child(div().text_sm().child(workflow.proposal.title.clone()))
                .child(div().text_xs().text_color(subtle).child(shown))
                .child(
                    div()
                        .id("summary-toggle")
                        .text_xs()
                        .text_color(primary)
                        .cursor_pointer()
                        .child(if open { "Less" } else { "More" })
                        .on_click(cx.listener(|studio, _, _, cx| {
                            studio.panels.summary_open = !studio.panels.summary_open;
                            cx.notify();
                        })),
                );
            let statuses =
                rlab_app::graph::substep_statuses(workflow, project, &self.workspace.agents);
            for (major_index, phase) in workflow.proposal.major_steps.iter().enumerate() {
                let folded = self.panels.groups.contains(&phase.id);
                let group = phase.id.clone();
                let title = div()
                    .h_flex()
                    .gap_2()
                    .items_center()
                    .text_sm()
                    .text_color(primary)
                    .child(
                        div()
                            .size(px(9.))
                            .rounded_sm()
                            .bg(graph::major_color(major_index)),
                    )
                    .child(phase.title.clone());
                board = board.child(div().pt_2().child(self.section_header(
                    &format!("group-{}", phase.id),
                    title,
                    folded,
                    move |panels| {
                        if !panels.groups.remove(&group) {
                            panels.groups.insert(group.clone());
                        }
                    },
                    cx,
                )));
                if folded {
                    continue;
                }
                for step in &phase.substeps {
                    let Some(id) = workflow.task_of(&step.id) else {
                        continue;
                    };
                    if project.card(id).is_none() {
                        continue;
                    }
                    let id = id.to_string();
                    let selected = self.workspace.selection.card.as_ref() == Some(&id);
                    let state = statuses
                        .get(&step.id)
                        .map_or("Unknown", |status| status.label());
                    board = board.child(
                        div()
                            .id(SharedString::from(format!("substep-{id}")))
                            .cursor_pointer()
                            .rounded_md()
                            .p_2()
                            .bg(if selected { accent } else { muted })
                            .child(step.title.clone())
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .items_center()
                                    .text_xs()
                                    .text_color(subtle)
                                    .children(activity::card_marker(
                                        &self.workspace.agents.state(&id),
                                        cx,
                                    ))
                                    .child(state)
                                    .children(self.backend_badge(&id).map(|backend| {
                                        div()
                                            .px_1()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(subtle)
                                            .child(backend)
                                    })),
                            )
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
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .items_center()
                            .text_xs()
                            .text_color(primary)
                            .children(activity::card_marker(&self.workspace.agents.state(&id), cx))
                            .child(label),
                    )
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
            return self.plan_review(&view.card_id, cx);
        }
        if let Some(workflow) = self
            .workspace
            .workflow
            .as_ref()
            .filter(|workflow| workflow.tasks.values().any(|id| id == &view.card_id))
        {
            let statuses = self
                .workspace
                .project
                .as_ref()
                .map(|project| {
                    rlab_app::graph::substep_statuses(workflow, project, &self.workspace.agents)
                })
                .unwrap_or_default();
            let current = workflow
                .substep_of_task(&view.card_id)
                .map(|step| step.id.clone());
            let tasks = workflow.tasks.clone();
            let open: graph::OnNodeClick = std::rc::Rc::new(move |studio, substep, _, _| {
                if let Some(task) = tasks.get(substep) {
                    studio.workspace.select_card(task);
                }
            });
            let graph_folded = self.panels.graph;
            pane = pane
                .child(div().text_xl().child(workflow.proposal.title.clone()))
                .child(self.section_header(
                    "graph",
                    div().text_sm().child("Graph"),
                    graph_folded,
                    |panels| panels.graph = !panels.graph,
                    cx,
                ));
            if !graph_folded {
                pane = pane.child(self.workflow_graph(
                    "workflow-graph",
                    &workflow.proposal,
                    |substep| graph::NodeLook {
                        status: statuses.get(substep).copied(),
                        selected: current.as_deref() == Some(substep),
                    },
                    open,
                    cx,
                ));
            }
            if let Some(step) = workflow.substep_of_task(&view.card_id) {
                pane = pane.child(self.substep_header(&view.card_id, &step.title, cx));
                if !step.summary.is_empty() {
                    pane = pane.child(div().text_sm().child(step.summary.clone()));
                }
                pane = pane.child(self.substep_feed(&view.card_id, cx));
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
                        // Clicking the open step closes it again.
                        let selection = &mut this.workspace.selection;
                        if selection.step.as_ref() == Some(&step) {
                            selection.step = None;
                            selection.event = None;
                        } else {
                            selection.step = Some(step.clone());
                        }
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
            .child(self.menu_bar.clone())
            .child(project_name)
            .child(self.create_controls(cx))
            .child(div().flex_1())
            .child(self.activity_button(cx))
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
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
                        "Keep running in the tray (quit from the tray menu)"
                    } else {
                        "Quit rlab. This desktop shows no tray icons; on GNOME, enable the \
                         AppIndicator extension to keep rlab running in the tray."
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
        self.appearance.layout(window);
        self.graph_view.sync_root(&self.workspace.root);
        let theme = cx.theme();
        let (background, foreground, danger) = (theme.background, theme.foreground, theme.danger);
        let top_bar = self.top_bar(cx);
        let banner = self.resume_banner(cx);
        let footer = self.status_bar(cx);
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
            let board = if self.panels.list {
                self.rail(
                    collapse::Side::Left,
                    "Workflow",
                    None,
                    |p| p.list = false,
                    cx,
                )
                .into_any_element()
            } else {
                self.board(cx).into_any_element()
            };
            let inspector = self.inspector_panel(cx);
            let agent = if self.panels.chat {
                let target = self.chat_target();
                let marker = activity::card_marker(&self.workspace.agents.state(&target), cx);
                self.rail(
                    collapse::Side::Right,
                    "Chat",
                    marker,
                    |p| p.chat = false,
                    cx,
                )
                .into_any_element()
            } else {
                self.agent_panel(cx).into_any_element()
            };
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
        let root = div().size_full().v_flex().track_focus(&self.focus);
        let mut layout = self
            .menu_actions(root, cx)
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
            .children(banner)
            .child(form)
            .child(body)
            .child(footer)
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
        if let Some(popover) = self.footer_popover(cx) {
            layout = layout.child(popover);
        }
        if let Some(menu) = self.activity_menu(cx) {
            layout = layout.child(menu);
        }
        // An agent's question pops up over everything, whichever card is selected.
        if let Some(popup) = self.question_popup(cx) {
            layout = layout.child(popup);
        }
        layout
    }
}

/// Apps started from a desktop menu or Finder do not get the shell's PATH, so `claude`,
/// `codex` and `uv` (usually in ~/.local/bin or Homebrew) would not be found. Add the
/// usual tool folders that exist and are missing.
fn extend_path() {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = &home {
        candidates.push(home.join(".local/bin"));
        candidates.push(home.join(".cargo/bin"));
    }
    candidates.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&current).collect();
    for candidate in candidates {
        if candidate.is_dir() && !paths.contains(&candidate) {
            paths.push(candidate);
        }
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        // SAFETY: called first thing in main, before any other thread exists.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

fn main() {
    extend_path();
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| projects::recent().into_iter().next())
        .unwrap_or_else(|| PathBuf::from("."));
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            // The app id matches the installed rlab.desktop entry, so the desktop
            // shows rlab's icon for the window.
            let options = WindowOptions {
                app_id: Some(APP_ID.to_string()),
                ..WindowOptions::default()
            };
            let (window_handle, studio) = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| Studio::new(root, window, cx))
            })
            .expect("failed to open studio window");
            let (tray_actions, actions) = async_channel::bounded(16);
            let tray = if tray::host_available() {
                tray::create(tray_actions)
            } else {
                Err("this desktop shows no tray icons".to_string())
            };
            match tray {
                Ok(icon) => {
                    studio.update(cx, |studio, cx| {
                        studio.tray_icon = Some(icon);
                        cx.notify();
                    });
                }
                // Without a tray, closing quits as usual: hiding the window would leave
                // no way back to it. The close button's tooltip says how to get a tray.
                Err(error) => eprintln!("rlab runs without a tray icon: {error}"),
            }
            // With a tray, closing the window keeps rlab running there; Quit is in the
            // tray menu.
            let keep_in_tray = studio.read(cx).tray_icon.is_some();
            let _ = window_handle.update(cx, |_, window, cx| {
                window.on_window_should_close(cx, move |window, _| {
                    if keep_in_tray {
                        window.minimize_window();
                    }
                    !keep_in_tray
                });
            });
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
