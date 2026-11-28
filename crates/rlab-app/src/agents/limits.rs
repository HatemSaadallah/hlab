//! Remembering usage limits per backend. A session that hits its backend's limit marks
//! only itself; once it ended, or rlab restarted, rlab forgot the limit and moved agents
//! onto a backend that was still out of quota (seen with AGY on 2026-11-28). The limit is
//! now kept in `.rlab/state/backends.json` until the backend resets.

use std::path::Path;

use rlab_core::agent::LimitStatus;
use rlab_core::types::AgentBackend;

use super::Agents;

/// How long a limit is assumed to last when the backend did not say when it resets.
const UNKNOWN_RESET_SECS: u64 = 3600;

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

impl Agents {
    /// Whether `backend` is at its usage limit: a live session says so, or a limit
    /// remembered from an earlier session has not reset yet.
    pub fn backend_at_limit(&self, backend: AgentBackend) -> bool {
        let live = self.live.values().any(|live| {
            live.backend() == backend && (live.limit_hit || live.snooze_until.is_some())
        });
        let remembered = self
            .backends
            .limits
            .get(&backend)
            .is_some_and(|resets_at| *resets_at > unix_now());
        live || remembered
    }

    /// When `backend`'s limit resets, if it is at its limit (0 when nobody said).
    pub fn limit_resets_at(&self, backend: AgentBackend) -> Option<u64> {
        if !self.backend_at_limit(backend) {
            return None;
        }
        let from_sessions = self
            .live
            .values()
            .filter(|live| live.backend() == backend)
            .filter_map(|live| live.usage.as_ref().map(|usage| usage.resets_at))
            .max()
            .unwrap_or(0);
        let remembered = self.backends.limits.get(&backend).copied().unwrap_or(0);
        Some(from_sessions.max(remembered))
    }

    /// Record limits that live sessions reported, and forget those a session has seen
    /// lifted. Returns an error to show when the record cannot be written.
    pub(super) fn remember_limits(&mut self, root: &Path) -> Option<String> {
        let now = unix_now();
        let mut limits = self.backends.limits.clone();
        limits.retain(|_, resets_at| *resets_at > now);
        for live in self.live.values() {
            let backend = live.backend();
            let usage = live.usage.as_ref();
            if live.limit_hit {
                let reported = usage.map_or(0, |usage| usage.resets_at);
                let resets_at = if reported > now {
                    reported
                } else {
                    now + UNKNOWN_RESET_SECS
                };
                let known = limits.entry(backend).or_insert(resets_at);
                *known = (*known).max(resets_at);
            } else if usage.is_some_and(|usage| usage.status == LimitStatus::Allowed) {
                limits.remove(&backend);
            }
        }
        if limits == self.backends.limits {
            return None;
        }
        self.backends.limits = limits;
        self.backends
            .save(root)
            .err()
            .map(|err| format!("Cannot record the backends' usage limits: {err}"))
    }
}
