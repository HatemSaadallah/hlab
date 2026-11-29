//! The footer's quick edits: save the choice first, then apply it to a live agent when
//! one runs on the backend concerned. The settings are read fresh for every edit, and an
//! unreadable file refuses the edit: saving defaults over it would wipe the researcher's
//! other settings.

use rlab_app::agents::{AgentCommand, LEAD_ID};
use rlab_app::workspace::Workspace;
use rlab_core::checker::config::{ProjectChecks, save_primary_checker};
use rlab_core::project::settings::{self, AgentSettings};
use rlab_core::types::{AgentBackend, CheckerBackend, Effort, Model, PermissionMode};

use super::cache;
use super::checker::{CheckerSummary, model_after_backend_change};

/// Run `edit`, and return any error it left on the workspace as this call's error, so
/// the popover shows it beside the choice instead of across the top of the window. The
/// footer's cache is dropped either way, so the footer shows the result at once.
pub fn reporting(
    workspace: &mut Workspace,
    edit: impl FnOnce(&mut Workspace) -> Result<(), String>,
) -> Result<(), String> {
    let earlier = workspace.error.take();
    let result = edit(workspace);
    let raised = workspace.error.take();
    workspace.error = earlier;
    cache::invalidate_root(&workspace.root);
    result?;
    raised.map_or(Ok(()), Err)
}

fn settings_for_edit(workspace: &Workspace) -> Result<AgentSettings, String> {
    settings::load(&workspace.root).map_err(|err| format!("Cannot change the settings: {err}"))
}

fn save(workspace: &Workspace, agents: &AgentSettings) -> Result<(), String> {
    settings::save_agents(&workspace.root, agents)
        .map_err(|err| format!("Cannot save the settings: {err}"))
}

/// A trimmed model id, or `None` for the backend's default.
fn optional_model(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The selected card, unless it is the lead.
fn selected_substep(workspace: &Workspace) -> Option<String> {
    workspace
        .selection
        .card
        .clone()
        .filter(|card| card != LEAD_ID)
}

/// Whether `card_id` has a session on `backend` (running or not) to switch.
fn live_on(workspace: &Workspace, card_id: &str, backend: AgentBackend) -> bool {
    workspace
        .agents
        .live
        .get(card_id)
        .is_some_and(|live| live.backend() == backend)
}

/// The command that moves a session on `backend` to `model`.
pub fn model_switch(backend: AgentBackend, model: Option<String>) -> AgentCommand {
    match backend {
        AgentBackend::Claude => {
            AgentCommand::SwitchModel(Model::parse(model.as_deref().unwrap_or_default()))
        }
        AgentBackend::Codex | AgentBackend::Agy => AgentCommand::SwitchBackendModel(model),
    }
}

/// [`model_switch`] that does not wait for the agent's turn to end.
pub fn model_switch_now(backend: AgentBackend, model: Option<String>) -> AgentCommand {
    match backend {
        AgentBackend::Claude => {
            AgentCommand::SwitchModelNow(Model::parse(model.as_deref().unwrap_or_default()))
        }
        AgentBackend::Codex | AgentBackend::Agy => AgentCommand::SwitchBackendModelNow(model),
    }
}

/// Save the work model every substep on `backend` shares, and switch the selected
/// substep's agent to it if it runs on that backend.
pub fn set_work_model(
    workspace: &mut Workspace,
    backend: AgentBackend,
    value: &str,
    now: bool,
) -> Result<(), String> {
    let model = optional_model(value);
    let mut agents = settings_for_edit(workspace)?;
    match backend {
        AgentBackend::Claude => agents.model = Model::parse(value),
        AgentBackend::Codex => agents.codex_model = model.clone(),
        AgentBackend::Agy => agents.agy_model = model.clone(),
    }
    save(workspace, &agents)?;
    if let Some(card) = selected_substep(workspace)
        && live_on(workspace, &card, backend)
    {
        let switch = if now {
            model_switch_now(backend, model)
        } else {
            model_switch(backend, model)
        };
        workspace.command(&card, switch);
    }
    Ok(())
}

/// Save the effort every substep shares, and pass it to the selected substep's agent.
pub fn set_work_effort(workspace: &mut Workspace, effort: Effort) -> Result<(), String> {
    let mut agents = settings_for_edit(workspace)?;
    agents.effort = effort;
    save(workspace, &agents)?;
    if let Some(card) = selected_substep(workspace) {
        workspace.command(&card, AgentCommand::SwitchEffort(effort));
    }
    Ok(())
}

/// Save the permission mode; agents use it from their next start.
pub fn set_permission_mode(workspace: &mut Workspace, mode: PermissionMode) -> Result<(), String> {
    let mut agents = settings_for_edit(workspace)?;
    agents.permission_mode = mode;
    save(workspace, &agents)
}

/// The command that moves the running lead to its own model on `backend`.
fn lead_switch(agents: &AgentSettings, backend: AgentBackend) -> AgentCommand {
    match backend {
        AgentBackend::Claude => AgentCommand::SwitchModel(agents.claude_model_for(LEAD_ID)),
        AgentBackend::Codex => AgentCommand::SwitchBackendModel(agents.codex_model_for(LEAD_ID)),
        AgentBackend::Agy => AgentCommand::SwitchBackendModel(agents.agy_model_for(LEAD_ID)),
    }
}

/// Save the lead's own model on `backend` (blank: the work model), and switch the lead
/// to it if it runs there.
pub fn set_lead_model(
    workspace: &mut Workspace,
    backend: AgentBackend,
    value: &str,
) -> Result<(), String> {
    let mut agents = settings_for_edit(workspace)?;
    let model = optional_model(value);
    match backend {
        AgentBackend::Claude => agents.lead.model = model.as_deref().map(Model::parse),
        AgentBackend::Codex => agents.lead.codex_model = model,
        AgentBackend::Agy => agents.lead.agy_model = model,
    }
    settings::save_lead_models(&workspace.root, &agents.lead)
        .map_err(|err| format!("Cannot save the lead's model: {err}"))?;
    if live_on(workspace, LEAD_ID, backend) {
        workspace.command(LEAD_ID, lead_switch(&agents, backend));
    }
    Ok(())
}

/// The project's first checker, read fresh for an edit.
fn checker_for_edit(workspace: &Workspace) -> Result<CheckerSummary, String> {
    let checks = ProjectChecks::load(&workspace.root)
        .map_err(|err| format!("Cannot change the checker: {err}"))?;
    Ok(CheckerSummary::read(Some(&checks)))
}

pub fn set_checks_enabled(workspace: &mut Workspace, enabled: bool) -> Result<(), String> {
    settings::save_checks_enabled(&workspace.root, enabled)
        .map_err(|err| format!("Cannot change independent checks: {err}"))
}

/// Point the first checker at `backend`, keeping its model only on the same backend.
pub fn set_checker_backend(
    workspace: &mut Workspace,
    backend: CheckerBackend,
) -> Result<(), String> {
    let current = checker_for_edit(workspace)?;
    let model =
        model_after_backend_change(current.backend, current.project_model.as_deref(), backend);
    save_checker(workspace, &current.name, backend, model.as_deref())
}

/// Give the first checker `value` as its model (blank: the backend's default).
pub fn set_checker_model(workspace: &mut Workspace, value: &str) -> Result<(), String> {
    let current = checker_for_edit(workspace)?;
    let backend = current.backend.unwrap_or_default();
    save_checker(workspace, &current.name, backend, Some(value))
}

fn save_checker(
    workspace: &Workspace,
    name: &str,
    backend: CheckerBackend,
    model: Option<&str>,
) -> Result<(), String> {
    save_primary_checker(&workspace.root, name, backend, model)
        .map_err(|err| format!("Cannot change the checker: {err}"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;

    fn workspace_with(config: &str) -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".rlab")).unwrap();
        std::fs::write(dir.path().join(".rlab/rlab.toml"), config).unwrap();
        let workspace = Workspace::open(dir.path(), Arc::new(|| {}));
        (dir, workspace)
    }

    fn config(root: &Path) -> String {
        std::fs::read_to_string(root.join(".rlab/rlab.toml")).unwrap()
    }

    #[test]
    fn a_work_model_is_saved_for_its_backend_only() {
        let (dir, mut workspace) = workspace_with("# mine\n[agents]\nmodel = \"opus\"\n");
        set_work_model(&mut workspace, AgentBackend::Codex, "  gpt-6.1-sol ", false).unwrap();
        let agents = settings::load(dir.path()).unwrap();
        assert_eq!(agents.codex_model.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(agents.model, Model::Opus);
        assert!(config(dir.path()).contains("# mine"));
        set_work_model(&mut workspace, AgentBackend::Codex, "", false).unwrap();
        assert_eq!(settings::load(dir.path()).unwrap().codex_model, None);
    }

    #[test]
    fn an_unreadable_settings_file_refuses_the_edit_and_is_kept() {
        let broken = "[agents\nmodel = 1\n";
        let (dir, mut workspace) = workspace_with(broken);
        let refused = set_permission_mode(&mut workspace, PermissionMode::Plan);
        assert!(
            refused
                .unwrap_err()
                .starts_with("Cannot change the settings")
        );
        assert_eq!(config(dir.path()), broken);
    }

    #[test]
    fn effort_and_permissions_are_saved() {
        let (dir, mut workspace) = workspace_with("");
        set_work_effort(&mut workspace, Effort::High).unwrap();
        set_permission_mode(&mut workspace, PermissionMode::Ask).unwrap();
        let agents = settings::load(dir.path()).unwrap();
        assert_eq!(agents.effort, Effort::High);
        assert_eq!(agents.permission_mode, PermissionMode::Ask);
    }

    #[test]
    fn the_lead_model_is_kept_apart_from_the_work_model() {
        let (dir, mut workspace) = workspace_with("[agents]\nmodel = \"sonnet\"\n");
        set_lead_model(&mut workspace, AgentBackend::Claude, "opus").unwrap();
        let agents = settings::load(dir.path()).unwrap();
        assert_eq!(agents.lead.model, Some(Model::Opus));
        assert_eq!(agents.model, Model::Sonnet);
        set_lead_model(&mut workspace, AgentBackend::Claude, " ").unwrap();
        assert_eq!(settings::load(dir.path()).unwrap().lead.model, None);
    }

    #[test]
    fn a_checker_keeps_its_model_only_on_the_same_backend() {
        let (dir, mut workspace) =
            workspace_with("[checkers.codex]\nbackend = \"codex\"\nmodel = \"o9\"\n");
        set_checker_backend(&mut workspace, CheckerBackend::Codex).unwrap();
        let kept = ProjectChecks::load(dir.path()).unwrap();
        assert_eq!(kept.checkers["codex"].model.as_deref(), Some("o9"));
        set_checker_backend(&mut workspace, CheckerBackend::Claude).unwrap();
        let moved = ProjectChecks::load(dir.path()).unwrap();
        assert_eq!(moved.checkers["codex"].backend, CheckerBackend::Claude);
        assert_eq!(moved.checkers["codex"].model, None);
        set_checker_model(&mut workspace, "opus").unwrap();
        let chosen = ProjectChecks::load(dir.path()).unwrap();
        assert_eq!(chosen.checkers["codex"].model.as_deref(), Some("opus"));
    }

    #[test]
    fn checks_can_be_turned_off_and_on() {
        let (dir, mut workspace) = workspace_with("");
        set_checks_enabled(&mut workspace, false).unwrap();
        assert!(!ProjectChecks::load(dir.path()).unwrap().check.enabled);
        set_checks_enabled(&mut workspace, true).unwrap();
        assert!(ProjectChecks::load(dir.path()).unwrap().check.enabled);
    }

    #[test]
    fn an_error_left_on_the_workspace_becomes_the_edit_error() {
        let (_dir, mut workspace) = workspace_with("");
        workspace.error = Some("an older problem".into());
        let result = reporting(&mut workspace, |workspace| {
            workspace.error = Some("Cannot save the backend: disk full".into());
            Ok(())
        });
        assert_eq!(result.unwrap_err(), "Cannot save the backend: disk full");
        assert_eq!(workspace.error.as_deref(), Some("an older problem"));
    }

    #[test]
    fn a_substep_backend_choice_is_saved_through_the_workspace() {
        let (dir, mut workspace) = workspace_with("");
        reporting(&mut workspace, |workspace| {
            workspace.set_substep_backend("r1", AgentBackend::Agy);
            Ok(())
        })
        .unwrap();
        let agents = settings::load(dir.path()).unwrap();
        assert_eq!(agents.backend_for("r1"), AgentBackend::Agy);
    }

    #[test]
    fn a_blank_claude_model_switches_to_the_default() {
        let command = model_switch(AgentBackend::Claude, None);
        assert!(matches!(command, AgentCommand::SwitchModel(Model::Default)));
        let command = model_switch(AgentBackend::Agy, Some("g".into()));
        assert!(matches!(command, AgentCommand::SwitchBackendModel(Some(id)) if id == "g"));
    }

    #[test]
    fn switching_now_asks_each_backend_for_the_model_without_waiting() {
        assert!(matches!(
            model_switch_now(AgentBackend::Claude, Some("sonnet".to_string())),
            AgentCommand::SwitchModelNow(Model::Sonnet)
        ));
        assert!(matches!(
            model_switch_now(AgentBackend::Codex, Some("g".to_string())),
            AgentCommand::SwitchBackendModelNow(Some(id)) if id == "g"
        ));
    }
}
