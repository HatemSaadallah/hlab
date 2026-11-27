//! What an agent may do without asking the researcher.

use serde::{Deserialize, Serialize};

/// A Claude Code `--permission-mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PermissionMode {
    /// Edit files without asking; commands still ask unless allowed.
    #[default]
    #[serde(rename = "acceptEdits")]
    AcceptEdits,
    /// Ask before every edit.
    #[serde(rename = "default")]
    Ask,
    /// Read and plan only. Planners always run this way.
    #[serde(rename = "plan")]
    Plan,
    /// Never ask: every tool call is allowed (`--dangerously-skip-permissions`). The
    /// gates and the independent checker still apply.
    #[serde(rename = "bypassPermissions")]
    BypassPermissions,
}

impl PermissionMode {
    pub const ALL: [PermissionMode; 4] = [
        PermissionMode::AcceptEdits,
        PermissionMode::Ask,
        PermissionMode::Plan,
        PermissionMode::BypassPermissions,
    ];

    /// The value for `claude --permission-mode`.
    pub fn flag(self) -> &'static str {
        match self {
            PermissionMode::AcceptEdits => "acceptEdits",
            PermissionMode::Ask => "default",
            PermissionMode::Plan => "plan",
            PermissionMode::BypassPermissions => "bypassPermissions",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PermissionMode::AcceptEdits => "Accept edits",
            PermissionMode::Ask => "Ask before edits",
            PermissionMode::Plan => "Plan only",
            PermissionMode::BypassPermissions => "Skip all prompts",
        }
    }
}
