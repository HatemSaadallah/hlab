//! The application menus (File, Edit, View, Workflow, Agents, Help) and their shortcuts.
//! On macOS they live in the system menu bar; on Linux and Windows the studio draws them
//! at the top of the window.

use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{GlobalState, WindowExt as _};
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::projects;

use crate::{DecreaseFont, IncreaseFont, ResetFont, Studio, pickers};

gpui_kit::actions!(
    rlab_studio,
    [
        NewProject,
        OpenProject,
        OpenSettings,
        Quit,
        NewPlan,
        OpenDecisionLog,
        AbandonWorkflow,
        ResumeAllAgents,
        StopAllAgents,
        About,
    ]
);

/// Register the menus and their shortcuts. Returns the in-window menu bar.
pub fn install(cx: &mut App) -> Entity<AppMenuBar> {
    if cx.platform_info().is_mac() {
        cx.bind_keys([
            KeyBinding::new("cmd-n", NewProject, None),
            KeyBinding::new("cmd-o", OpenProject, None),
            KeyBinding::new("cmd-,", OpenSettings, None),
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-shift-p", NewPlan, None),
        ]);
    } else {
        cx.bind_keys([
            KeyBinding::new("ctrl-n", NewProject, None),
            KeyBinding::new("ctrl-o", OpenProject, None),
            KeyBinding::new("ctrl-,", OpenSettings, None),
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("ctrl-shift-p", NewPlan, None),
        ]);
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.set_menus(menus());
    GlobalState::global_mut(cx).set_app_menus(menus().into_iter().map(Menu::owned).collect());
    AppMenuBar::new(cx)
}

/// The menus, built fresh for each caller (menus cannot be cloned).
fn menus() -> Vec<Menu> {
    vec![
        Menu::new("File").items([
            MenuItem::action("New Project…", NewProject),
            MenuItem::action("Open Project…", OpenProject),
            MenuItem::separator(),
            MenuItem::action("Settings", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Quit", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::action("Undo", Undo),
            MenuItem::action("Redo", Redo),
            MenuItem::separator(),
            MenuItem::action("Cut", Cut),
            MenuItem::action("Copy", Copy),
            MenuItem::action("Paste", Paste),
            MenuItem::separator(),
            MenuItem::action("Select All", SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Larger Text", IncreaseFont),
            MenuItem::action("Smaller Text", DecreaseFont),
            MenuItem::action("Reset Text Size", ResetFont),
            MenuItem::separator(),
            MenuItem::action("Appearance…", OpenSettings),
        ]),
        Menu::new("Workflow").items([
            MenuItem::action("New Plan from Prompt", NewPlan),
            MenuItem::action("Open Decision Log", OpenDecisionLog),
            MenuItem::separator(),
            MenuItem::action("Abandon Workflow", AbandonWorkflow),
        ]),
        Menu::new("Agents").items([
            MenuItem::action("Resume All Agents", ResumeAllAgents),
            MenuItem::action("Stop All Agents", StopAllAgents),
        ]),
        Menu::new("Help").items([MenuItem::action("About rlab", About)]),
    ]
}

impl Studio {
    /// The handlers for the menu actions, attached to the studio's root element.
    pub fn menu_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|studio, _: &NewProject, _, cx| {
            studio.create.show_new_project();
            cx.notify();
        }))
        .on_action(cx.listener(|studio, _: &OpenProject, window, cx| {
            studio.open_project(window, cx);
        }))
        .on_action(cx.listener(|studio, _: &OpenSettings, window, cx| {
            let root = studio.workspace.root.clone();
            studio.settings.open(&root, window, cx);
            cx.notify();
        }))
        .on_action(cx.listener(|studio, _: &NewPlan, _, cx| {
            studio.create.show_prompt();
            cx.notify();
        }))
        .on_action(cx.listener(|studio, _: &OpenDecisionLog, _, cx| {
            studio.inspector.show_decision_log();
            studio.log_view.invalidate();
            cx.notify();
        }))
        .on_action(cx.listener(|studio, _: &AbandonWorkflow, _, cx| {
            studio.workspace.abandon_workflow();
            cx.notify();
        }))
        .on_action(cx.listener(|studio, _: &ResumeAllAgents, window, cx| {
            let outcome = studio.workspace.resume_all_agents();
            if let Some(message) = resume_message(&outcome) {
                window.push_notification(message, cx);
            }
            cx.notify();
        }))
        .on_action(cx.listener(|studio, _: &StopAllAgents, _, cx| {
            let running: Vec<String> = studio.workspace.agents.live.keys().cloned().collect();
            for card in running {
                studio.workspace.command(&card, AgentCommand::Stop);
            }
            cx.notify();
        }))
        .on_action(cx.listener(|_, _: &About, window, cx| {
            let version = env!("CARGO_PKG_VERSION");
            window.push_notification(
                format!("rlab {version}: a studio for running coding agents on AI research."),
                cx,
            );
        }))
    }

    /// Pick a folder and open it as a project (or set one up there).
    pub fn open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    }
}

/// What to tell the researcher after "Resume all agents", if anything needs saying.
fn resume_message(outcome: &rlab_app::workspace::ResumeOutcome) -> Option<String> {
    if outcome.at_limit.is_empty() {
        return (outcome.resumed == 0).then(|| "No stopped or ready agents to resume.".to_string());
    }
    let mut backends: Vec<&str> = outcome.at_limit.iter().map(|(_, b)| b.label()).collect();
    backends.dedup();
    Some(format!(
        "Resumed {} agent(s). {} more wait because {} is at its usage limit.",
        outcome.resumed,
        outcome.at_limit.len(),
        backends.join(" and ")
    ))
}
