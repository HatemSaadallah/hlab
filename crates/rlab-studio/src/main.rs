//! Desktop project board, playbook and agent conversation.
mod agent;
mod appearance;
mod create;
mod inspect;

use gpui_kit::{
    component::{button::*, input::InputState, *},
    *,
};
use rlab_app::{projects, workspace::Workspace};
use std::{path::PathBuf, sync::Arc};

use appearance::Appearance;
use create::CreateForm;
use inspect::Inspector;

struct Studio {
    workspace: Workspace,
    composer: Entity<InputState>,
    appearance: Appearance,
    create: CreateForm,
    inspector: Inspector,
    show_appearance: bool,
}

impl Studio {
    fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
        Self {
            workspace,
            composer: cx.new(|cx| InputState::new(window, cx).placeholder("Message the agent…")),
            appearance: Appearance::load(window, cx),
            create: CreateForm::new(window, cx),
            inspector: Inspector::default(),
            show_appearance: false,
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
            .child(div().text_lg().child("Research cards"));
        if let Some(project) = &self.workspace.project {
            for card in &project.cards {
                let id = card.meta.id.clone();
                let selected = self.workspace.selection.card.as_ref() == Some(&id);
                let progress = self
                    .workspace
                    .progress
                    .get(&id)
                    .map_or(String::new(), |p| format!("{}/{} steps", p.done, p.total));
                let theme = cx.theme();
                let (accent, muted, primary) = (theme.accent, theme.muted, theme.primary);
                let subtle = theme.muted_foreground;
                board = board.child(
                    div()
                        .id(SharedString::from(id.clone()))
                        .cursor_pointer()
                        .rounded_md()
                        .p_3()
                        .bg(if selected { accent } else { muted })
                        .child(div().text_xs().text_color(primary).child(format!(
                            "{}  ·  {}",
                            card.meta.kind,
                            card.meta.status.name()
                        )))
                        .child(card.meta.title.clone())
                        .child(div().text_xs().text_color(subtle).child(progress))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.workspace.select_card(&id);
                            this.composer
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            cx.notify();
                        })),
                );
            }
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
        pane = pane
            .child(div().text_xl().child("Playbook"))
            .child(div().text_sm().child(view.card_id.clone()));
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
            .child(projects::display_name(&self.workspace.root))
            .child(
                Button::new("open")
                    .label("Open project")
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(request) = projects::open_with_picker() {
                            this.workspace.handle(request);
                            this.composer
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            cx.notify();
                        }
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
                let button = Button::new("appearance").label("Appearance");
                let button = if self.show_appearance {
                    button.primary()
                } else {
                    button
                };
                button.on_click(cx.listener(|this, _, _, cx| {
                    this.show_appearance = !this.show_appearance;
                    cx.notify();
                }))
            })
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
        let body = if self.show_appearance {
            div().flex_1().min_h_0().child(self.appearance_panel(cx))
        } else if self.workspace.project.is_none() {
            div().flex_1().min_h_0().p(self.appearance.padding()).child(
                "No research project here. Open one, or create a new project from the top bar.",
            )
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
        };
        let mut layout = div()
            .size_full()
            .v_flex()
            .bg(background)
            .text_color(foreground)
            .child(top_bar)
            .child(form)
            .child(body);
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
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| Studio::new(root, window, cx))
            })
            .expect("failed to open studio window");
        });
}
