//! The choices the footer's popovers offer, as the screens name them, mapped both ways to
//! the core types with exhaustive matches so a new core variant fails to compile here.

use hlab_app::graph::SubstepStatus;
use hlab_core::checker::config::{CHECKER_BACKENDS, backend_label};
use hlab_core::types::{AgentBackend, CheckerBackend, Effort, PermissionMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum BackendChoice {
    Claude,
    Codex,
    Agy,
}

impl From<AgentBackend> for BackendChoice {
    fn from(backend: AgentBackend) -> Self {
        match backend {
            AgentBackend::Claude => BackendChoice::Claude,
            AgentBackend::Codex => BackendChoice::Codex,
            AgentBackend::Agy => BackendChoice::Agy,
        }
    }
}

impl From<BackendChoice> for AgentBackend {
    fn from(choice: BackendChoice) -> Self {
        match choice {
            BackendChoice::Claude => AgentBackend::Claude,
            BackendChoice::Codex => AgentBackend::Codex,
            BackendChoice::Agy => AgentBackend::Agy,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum CheckerBackendChoice {
    Codex,
    Claude,
    Agy,
    Command,
}

impl From<CheckerBackend> for CheckerBackendChoice {
    fn from(backend: CheckerBackend) -> Self {
        match backend {
            CheckerBackend::Codex => CheckerBackendChoice::Codex,
            CheckerBackend::Claude => CheckerBackendChoice::Claude,
            CheckerBackend::Agy => CheckerBackendChoice::Agy,
            CheckerBackend::Command => CheckerBackendChoice::Command,
        }
    }
}

impl From<CheckerBackendChoice> for CheckerBackend {
    fn from(choice: CheckerBackendChoice) -> Self {
        match choice {
            CheckerBackendChoice::Codex => CheckerBackend::Codex,
            CheckerBackendChoice::Claude => CheckerBackend::Claude,
            CheckerBackendChoice::Agy => CheckerBackend::Agy,
            CheckerBackendChoice::Command => CheckerBackend::Command,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum EffortChoice {
    Default,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<Effort> for EffortChoice {
    fn from(effort: Effort) -> Self {
        match effort {
            Effort::Default => EffortChoice::Default,
            Effort::Low => EffortChoice::Low,
            Effort::Medium => EffortChoice::Medium,
            Effort::High => EffortChoice::High,
            Effort::Xhigh => EffortChoice::Xhigh,
            Effort::Max => EffortChoice::Max,
        }
    }
}

impl From<EffortChoice> for Effort {
    fn from(choice: EffortChoice) -> Self {
        match choice {
            EffortChoice::Default => Effort::Default,
            EffortChoice::Low => Effort::Low,
            EffortChoice::Medium => Effort::Medium,
            EffortChoice::High => Effort::High,
            EffortChoice::Xhigh => Effort::Xhigh,
            EffortChoice::Max => Effort::Max,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionChoice {
    AcceptEdits,
    Ask,
    Plan,
    SkipPrompts,
}

impl From<PermissionMode> for PermissionChoice {
    fn from(mode: PermissionMode) -> Self {
        match mode {
            PermissionMode::AcceptEdits => PermissionChoice::AcceptEdits,
            PermissionMode::Ask => PermissionChoice::Ask,
            PermissionMode::Plan => PermissionChoice::Plan,
            PermissionMode::BypassPermissions => PermissionChoice::SkipPrompts,
        }
    }
}

impl From<PermissionChoice> for PermissionMode {
    fn from(choice: PermissionChoice) -> Self {
        match choice {
            PermissionChoice::AcceptEdits => PermissionMode::AcceptEdits,
            PermissionChoice::Ask => PermissionMode::Ask,
            PermissionChoice::Plan => PermissionMode::Plan,
            PermissionChoice::SkipPrompts => PermissionMode::BypassPermissions,
        }
    }
}

/// Where an unfinished substep of the workflow stands, for the ETA rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum SubstepStanding {
    Waiting,
    Ready,
    Queued,
    Working,
    NeedsYou,
    Paused,
    Checking,
    Done,
    OutOfDate,
    Blocked,
    Abandoned,
}

impl From<SubstepStatus> for SubstepStanding {
    fn from(status: SubstepStatus) -> Self {
        match status {
            SubstepStatus::Waiting => SubstepStanding::Waiting,
            SubstepStatus::Ready => SubstepStanding::Ready,
            SubstepStatus::Queued => SubstepStanding::Queued,
            SubstepStatus::Working => SubstepStanding::Working,
            SubstepStatus::NeedsYou => SubstepStanding::NeedsYou,
            SubstepStatus::Paused => SubstepStanding::Paused,
            SubstepStatus::RunGoing | SubstepStatus::PlanReview => SubstepStanding::Working,
            SubstepStatus::Checking => SubstepStanding::Checking,
            SubstepStatus::Done => SubstepStanding::Done,
            SubstepStatus::OutOfDate => SubstepStanding::OutOfDate,
            SubstepStatus::Blocked => SubstepStanding::Blocked,
            SubstepStatus::Abandoned => SubstepStanding::Abandoned,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BackendOption {
    pub id: BackendChoice,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckerBackendOption {
    pub id: CheckerBackendChoice,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EffortOption {
    pub id: EffortChoice,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOption {
    pub id: PermissionChoice,
    pub label: String,
    /// What the mode lets an agent do, in a few words.
    pub hint: String,
    /// Asked before the footer saves this mode, which a misclick must not turn on.
    pub confirm: Option<String>,
}

pub fn backend_options() -> Vec<BackendOption> {
    AgentBackend::ALL
        .into_iter()
        .map(|backend| BackendOption {
            id: backend.into(),
            label: backend.label().to_string(),
        })
        .collect()
}

pub fn checker_backend_options() -> Vec<CheckerBackendOption> {
    CHECKER_BACKENDS
        .into_iter()
        .map(|backend| CheckerBackendOption {
            id: backend.into(),
            label: checker_backend_label(backend).to_string(),
        })
        .collect()
}

/// "Custom command" reads better than the bare "Command" in a picker.
fn checker_backend_label(backend: CheckerBackend) -> &'static str {
    match backend {
        CheckerBackend::Command => "Custom command",
        other => backend_label(other),
    }
}

pub fn effort_options() -> Vec<EffortOption> {
    Effort::ALL
        .into_iter()
        .map(|effort| EffortOption {
            id: effort.into(),
            label: effort.label().to_string(),
        })
        .collect()
}

pub fn permission_options() -> Vec<PermissionOption> {
    PermissionMode::ALL
        .into_iter()
        .map(|mode| PermissionOption {
            id: mode.into(),
            label: mode.label().to_string(),
            hint: permission_hint(mode).to_string(),
            confirm: permission_confirm(mode).map(str::to_string),
        })
        .collect()
}

fn permission_confirm(mode: PermissionMode) -> Option<&'static str> {
    match mode {
        PermissionMode::BypassPermissions => Some(
            "Every agent started from now on will run commands, edit and delete files without asking you.",
        ),
        PermissionMode::AcceptEdits | PermissionMode::Ask | PermissionMode::Plan => None,
    }
}

fn permission_hint(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::AcceptEdits => "Edits files freely, asks before other actions",
        PermissionMode::Ask => "Asks you before every edit",
        PermissionMode::Plan => "Reads and plans, changes nothing",
        PermissionMode::BypassPermissions => "Never asks; use with care",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_backend_round_trips_through_its_choice() {
        for backend in AgentBackend::ALL {
            assert_eq!(AgentBackend::from(BackendChoice::from(backend)), backend);
        }
        for backend in CHECKER_BACKENDS {
            let choice = CheckerBackendChoice::from(backend);
            assert_eq!(CheckerBackend::from(choice), backend);
        }
    }

    #[test]
    fn every_effort_and_permission_round_trips_through_its_choice() {
        for effort in Effort::ALL {
            assert_eq!(Effort::from(EffortChoice::from(effort)), effort);
        }
        for mode in PermissionMode::ALL {
            assert_eq!(PermissionMode::from(PermissionChoice::from(mode)), mode);
        }
    }

    #[test]
    fn only_skipping_all_prompts_asks_first() {
        let asking: Vec<PermissionChoice> = permission_options()
            .into_iter()
            .filter(|option| option.confirm.is_some())
            .map(|option| option.id)
            .collect();
        assert_eq!(
            asking,
            [PermissionChoice::from(PermissionMode::BypassPermissions)]
        );
    }

    #[test]
    fn the_custom_command_checker_is_named_in_plain_words() {
        let labels: Vec<String> = checker_backend_options()
            .into_iter()
            .map(|option| option.label)
            .collect();
        assert_eq!(labels, ["Codex", "Claude", "AGY", "Custom command"]);
    }
}
