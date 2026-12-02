//! Which backend each agent runs on beyond the project settings: a temporary fallback
//! while one backend is at its usage limit ("Continue with Codex"), and the backend each
//! agent last ran on, so a conversation that moves between backends gets a handoff.
//! Kept in `.hlab/state/backends.json` (not committed) so both survive a restart.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hlab_core::types::AgentBackend;
use serde::{Deserialize, Serialize};

pub fn path(root: &Path) -> PathBuf {
    hlab_core::project::layout::state_dir(root).join("backends.json")
}

/// Agents configured for `from` run on `to` instead, until `until` (Unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fallback {
    pub from: AgentBackend,
    pub to: AgentBackend,
    /// When `from`'s usage limit resets; 0 when it was not reported, in which case the
    /// fallback lasts until the researcher ends it.
    pub until: u64,
}

impl Fallback {
    pub fn expired(&self, now: u64) -> bool {
        self.until > 0 && now >= self.until
    }

    /// The backend an agent configured for `configured` should start on.
    pub fn apply(&self, configured: AgentBackend) -> AgentBackend {
        if configured == self.from {
            self.to
        } else {
            configured
        }
    }

    /// For the footer and banners, e.g. "Running on Codex until Claude resets at 14:05".
    pub fn describe(&self) -> String {
        let (from, to) = (self.from.label(), self.to.label());
        match crate::time::local_clock(self.until).filter(|_| self.until > 0) {
            Some(time) => format!("Running on {to} until {from} resets at {time}"),
            None => format!("Running on {to} while {from} is at its limit"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendState {
    #[serde(default)]
    pub fallback: Option<Fallback>,
    /// The backend each agent last ran on.
    #[serde(default)]
    pub last_used: BTreeMap<String, AgentBackend>,
    /// Backends known to be at their usage limit, with when it resets (Unix seconds), so
    /// the limit outlives the session that hit it and a restart of hlab.
    #[serde(default)]
    pub limits: BTreeMap<AgentBackend, u64>,
}

impl BackendState {
    pub fn load(root: &Path) -> hlab_core::Result<BackendState> {
        Ok(hlab_core::util::fs::read_json(&path(root))?.unwrap_or_default())
    }

    pub fn save(&self, root: &Path) -> hlab_core::Result<()> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|source| hlab_core::Error::Trace { line: 0, source })?;
        hlab_core::util::fs::write_atomic(&path(root), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fallback_moves_only_agents_on_the_limited_backend() {
        let fallback = Fallback {
            from: AgentBackend::Claude,
            to: AgentBackend::Codex,
            until: 100,
        };
        assert_eq!(fallback.apply(AgentBackend::Claude), AgentBackend::Codex);
        assert_eq!(fallback.apply(AgentBackend::Agy), AgentBackend::Agy);
    }

    #[test]
    fn a_fallback_without_a_reset_time_never_expires() {
        let open_ended = Fallback {
            from: AgentBackend::Claude,
            to: AgentBackend::Codex,
            until: 0,
        };
        assert!(!open_ended.expired(u64::MAX));
        let timed = Fallback {
            until: 50,
            ..open_ended
        };
        assert!(!timed.expired(49));
        assert!(timed.expired(50));
    }

    #[test]
    fn the_state_round_trips_through_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = BackendState {
            fallback: Some(Fallback {
                from: AgentBackend::Claude,
                to: AgentBackend::Agy,
                until: 7,
            }),
            ..BackendState::default()
        };
        state.last_used.insert("e0001".into(), AgentBackend::Agy);
        state.save(dir.path()).unwrap();
        assert_eq!(BackendState::load(dir.path()).unwrap(), state);
    }
}
