//! The choices the dialog offers, mapped from the core enums with exhaustive matches so
//! a new core variant fails to compile here instead of disappearing from the screen.

use hlab_core::types::{AgentBackend, CheckerBackend, Effort, Model, PermissionMode};
use serde::{Deserialize, Serialize};

/// One option of a choice: its value, what the button says, and a line explaining it.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SettingsChoice<T> {
    pub value: T,
    pub label: String,
    pub hint: String,
}

fn choice<T>(value: T, label: &str, hint: &str) -> SettingsChoice<T> {
    SettingsChoice {
        value,
        label: label.to_string(),
        hint: hint.to_string(),
    }
}

/// Which coding agent does the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum RunsOn {
    Claude,
    Codex,
    Agy,
}

impl From<AgentBackend> for RunsOn {
    fn from(backend: AgentBackend) -> Self {
        match backend {
            AgentBackend::Claude => RunsOn::Claude,
            AgentBackend::Codex => RunsOn::Codex,
            AgentBackend::Agy => RunsOn::Agy,
        }
    }
}

impl From<RunsOn> for AgentBackend {
    fn from(backend: RunsOn) -> Self {
        match backend {
            RunsOn::Claude => AgentBackend::Claude,
            RunsOn::Codex => AgentBackend::Codex,
            RunsOn::Agy => AgentBackend::Agy,
        }
    }
}

impl RunsOn {
    /// The program's name as researchers know it.
    pub fn program(self) -> &'static str {
        match self {
            RunsOn::Claude => "Claude Code",
            RunsOn::Codex => "Codex",
            RunsOn::Agy => "AGY",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            RunsOn::Claude => "Uses your Claude subscription or an Anthropic API key.",
            RunsOn::Codex => "Uses your ChatGPT sign-in.",
            RunsOn::Agy => "Uses Antigravity CLI. It has no effort setting.",
        }
    }
}

pub fn backends() -> Vec<SettingsChoice<RunsOn>> {
    AgentBackend::ALL
        .into_iter()
        .map(RunsOn::from)
        .map(|backend| choice(backend, backend.program(), backend.hint()))
        .collect()
}

pub fn claude_models() -> Vec<SettingsChoice<String>> {
    Model::CHOICES
        .iter()
        .map(|model| {
            let hint = match model {
                Model::Default => "Claude Code's own default model.",
                Model::Fable | Model::Opus | Model::Sonnet | Model::Haiku => {
                    "The latest model of this family."
                }
                Model::Id(_) => "A model ID you entered.",
            };
            choice(model.as_str().to_string(), model.label(), hint)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum EffortLevel {
    Default,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<Effort> for EffortLevel {
    fn from(effort: Effort) -> Self {
        match effort {
            Effort::Default => EffortLevel::Default,
            Effort::Low => EffortLevel::Low,
            Effort::Medium => EffortLevel::Medium,
            Effort::High => EffortLevel::High,
            Effort::Xhigh => EffortLevel::Xhigh,
            Effort::Max => EffortLevel::Max,
        }
    }
}

impl From<EffortLevel> for Effort {
    fn from(effort: EffortLevel) -> Self {
        match effort {
            EffortLevel::Default => Effort::Default,
            EffortLevel::Low => Effort::Low,
            EffortLevel::Medium => Effort::Medium,
            EffortLevel::High => Effort::High,
            EffortLevel::Xhigh => Effort::Xhigh,
            EffortLevel::Max => Effort::Max,
        }
    }
}

pub fn efforts() -> Vec<SettingsChoice<EffortLevel>> {
    Effort::ALL
        .into_iter()
        .map(|effort| {
            let hint = match effort {
                Effort::Default => "Let the agent decide.",
                Effort::Low | Effort::Medium => "Quicker answers, less of your usage limit.",
                Effort::High | Effort::Xhigh | Effort::Max => {
                    "More reasoning; uses more of your usage limit."
                }
            };
            choice(EffortLevel::from(effort), effort.label(), hint)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionLevel {
    AcceptEdits,
    Ask,
    Plan,
    BypassPermissions,
}

impl From<PermissionMode> for PermissionLevel {
    fn from(mode: PermissionMode) -> Self {
        match mode {
            PermissionMode::AcceptEdits => PermissionLevel::AcceptEdits,
            PermissionMode::Ask => PermissionLevel::Ask,
            PermissionMode::Plan => PermissionLevel::Plan,
            PermissionMode::BypassPermissions => PermissionLevel::BypassPermissions,
        }
    }
}

impl From<PermissionLevel> for PermissionMode {
    fn from(mode: PermissionLevel) -> Self {
        match mode {
            PermissionLevel::AcceptEdits => PermissionMode::AcceptEdits,
            PermissionLevel::Ask => PermissionMode::Ask,
            PermissionLevel::Plan => PermissionMode::Plan,
            PermissionLevel::BypassPermissions => PermissionMode::BypassPermissions,
        }
    }
}

pub fn permissions() -> Vec<SettingsChoice<PermissionLevel>> {
    PermissionMode::ALL
        .into_iter()
        .map(|mode| {
            let hint = match mode {
                PermissionMode::AcceptEdits => "Edits files freely; asks before other commands.",
                PermissionMode::Ask => "Asks you before every edit.",
                PermissionMode::Plan => "Reads and plans, but changes nothing.",
                PermissionMode::BypassPermissions => {
                    "Never asks. Questions and remote runs still reach you."
                }
            };
            choice(PermissionLevel::from(mode), mode.label(), hint)
        })
        .collect()
}

/// The program that checks a substep's work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum CheckerProgram {
    Codex,
    Claude,
    Agy,
    Command,
}

impl From<CheckerBackend> for CheckerProgram {
    fn from(backend: CheckerBackend) -> Self {
        match backend {
            CheckerBackend::Codex => CheckerProgram::Codex,
            CheckerBackend::Claude => CheckerProgram::Claude,
            CheckerBackend::Agy => CheckerProgram::Agy,
            CheckerBackend::Command => CheckerProgram::Command,
        }
    }
}

impl From<CheckerProgram> for CheckerBackend {
    fn from(program: CheckerProgram) -> Self {
        match program {
            CheckerProgram::Codex => CheckerBackend::Codex,
            CheckerProgram::Claude => CheckerBackend::Claude,
            CheckerProgram::Agy => CheckerBackend::Agy,
            CheckerProgram::Command => CheckerBackend::Command,
        }
    }
}

impl CheckerProgram {
    pub fn label(self) -> &'static str {
        match self {
            CheckerProgram::Codex => "Codex CLI",
            CheckerProgram::Claude => "Claude Code",
            CheckerProgram::Agy => "AGY CLI",
            CheckerProgram::Command => "Custom command",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            CheckerProgram::Codex => "A second opinion from a different model family.",
            CheckerProgram::Claude => "Claude Code reviews the work in a fresh session.",
            CheckerProgram::Agy => "Antigravity CLI reviews the work.",
            CheckerProgram::Command => "Your own script, set up in .hlab/hlab.toml.",
        }
    }
}

pub fn checker_programs() -> Vec<SettingsChoice<CheckerProgram>> {
    hlab_core::checker::config::CHECKER_BACKENDS
        .into_iter()
        .map(CheckerProgram::from)
        .map(|program| choice(program, program.label(), program.hint()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_core_choice_is_offered_once() {
        assert_eq!(backends().len(), AgentBackend::ALL.len());
        assert_eq!(efforts().len(), Effort::ALL.len());
        assert_eq!(permissions().len(), PermissionMode::ALL.len());
        assert_eq!(checker_programs().len(), 4);
        assert_eq!(claude_models()[0].value, "default");
    }

    #[test]
    fn mappings_round_trip() {
        for backend in AgentBackend::ALL {
            assert_eq!(AgentBackend::from(RunsOn::from(backend)), backend);
        }
        for mode in PermissionMode::ALL {
            assert_eq!(PermissionMode::from(PermissionLevel::from(mode)), mode);
        }
        for effort in Effort::ALL {
            assert_eq!(Effort::from(EffortLevel::from(effort)), effort);
        }
    }
}
