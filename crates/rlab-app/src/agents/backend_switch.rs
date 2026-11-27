//! Moving agents between backends: the researcher's choice for one card, "continue with"
//! another backend while one is at its usage limit (a fallback that queued and newly
//! started agents follow too, until the limit resets), and the handoff and decision-log
//! entry that go with every move. A move never cuts off a turn: it waits for it to end.

use rlab_core::project::decisions::{self, Author, Entry};
use rlab_core::types::AgentBackend;

use super::backends::Fallback;
use super::live::{Deferred, LiveSession, SwitchReason, handoff_message_with_trace, unix_now};
use super::{AgentContext, Agents};

impl Agents {
    /// The backend an agent configured for `configured` starts on, honouring a fallback.
    pub fn backend_to_start(&self, configured: AgentBackend) -> AgentBackend {
        match self.active_fallback() {
            Some(fallback) => fallback.apply(configured),
            None => configured,
        }
    }

    /// The "continue with" fallback, while it lasts.
    pub fn active_fallback(&self) -> Option<Fallback> {
        self.backends
            .fallback
            .filter(|fallback| !fallback.expired(unix_now()))
    }

    /// Whether agents on `backend` are stopped by its usage limit right now.
    pub fn backend_at_limit(&self, backend: AgentBackend) -> bool {
        self.live.values().any(|live| {
            live.backend() == backend && (live.limit_hit || live.snooze_until.is_some())
        })
    }

    /// Move `card_id`'s live session to `target` (its setting is already saved): only
    /// the config when it is not running, now when it is between turns, else once the
    /// current turn ends.
    pub(super) fn switch_backend(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        target: AgentBackend,
    ) -> Option<String> {
        let chosen = target;
        let target = self.backend_to_start(chosen);
        let fallback_note = self
            .active_fallback()
            .filter(|_| target != chosen)
            .map(|fallback| format!("{}.", fallback.describe()));
        let live = self.live.get_mut(card_id)?;
        if let Some(note) = fallback_note {
            live.notice(&note, false);
        }
        if live.backend() == target {
            if matches!(live.deferred, Some(Deferred::Backend { .. })) {
                live.deferred = None;
                live.notice(&format!("Stays on {}.", target.label()), false);
            }
            return None;
        }
        if !live.running() {
            // The next start hands the work over; a snooze for the old backend's limit
            // would only start it on the new one at an arbitrary time.
            live.snooze_until = None;
            live.notice(
                &format!("Runs on {} from its next start.", target.label()),
                false,
            );
            return None;
        }
        if !live.between_turns() {
            live.defer(Deferred::Backend {
                target,
                reason: SwitchReason::Researcher,
            });
            return None;
        }
        self.move_session(ctx, card_id, target, &SwitchReason::Researcher)
    }

    /// Continue `trigger_card`, and every agent on its backend stopped by the usage
    /// limit, on `target`; agents that start later follow until the limit resets.
    pub(super) fn continue_with_backend(
        &mut self,
        ctx: &AgentContext,
        trigger_card: &str,
        target: AgentBackend,
    ) -> Option<String> {
        let trigger = self.live.get(trigger_card)?;
        let from = trigger.backend();
        if from == target {
            return None;
        }
        let until = self
            .live
            .values()
            .filter(|live| live.backend() == from)
            .filter_map(|live| live.usage.map(|usage| usage.resets_at))
            .max()
            .unwrap_or(0);
        let fallback = Fallback {
            from,
            to: target,
            until,
        };
        let mut error = self.set_fallback(ctx, Some(fallback), Author::Researcher);
        let paused: Vec<String> = self
            .live
            .iter()
            .filter(|(id, live)| {
                live.backend() == from
                    && (id.as_str() == trigger_card
                        || live.limit_hit
                        || live.snooze_until.is_some())
            })
            .map(|(id, _)| id.clone())
            .collect();
        for card_id in paused {
            error = self
                .move_when_free(ctx, &card_id, target, SwitchReason::UsageLimit)
                .or(error);
        }
        error
    }

    /// End the fallback (the researcher asked, or the limit reset) and move agents that
    /// only ran on the fallback back to their configured backend.
    pub(super) fn end_fallback(
        &mut self,
        ctx: &AgentContext,
        reason: SwitchReason,
    ) -> Option<String> {
        let fallback = self.backends.fallback?;
        let author = author_for(&reason);
        let mut error = self.set_fallback(ctx, None, author);
        let settings = match rlab_core::project::settings::load(ctx.root) {
            Ok(settings) => settings,
            Err(err) => return Some(format!("Cannot read the agent settings: {err}")),
        };
        let moved_back: Vec<String> = self
            .live
            .iter()
            .filter(|(id, live)| {
                // Stopped agents hand over when they next start.
                live.running()
                    && live.backend() == fallback.to
                    && settings.backend_for(id) == fallback.from
            })
            .map(|(id, _)| id.clone())
            .collect();
        for card_id in moved_back {
            error = self
                .move_when_free(ctx, &card_id, fallback.from, reason.clone())
                .or(error);
        }
        error
    }

    /// Save the fallback and log the change.
    fn set_fallback(
        &mut self,
        ctx: &AgentContext,
        fallback: Option<Fallback>,
        author: Author,
    ) -> Option<String> {
        let previous = self.backends.fallback;
        self.backends.fallback = fallback;
        let what = match (fallback, previous) {
            (Some(fallback), _) => format!(
                "Agents on {} continue on {}: {}",
                fallback.from.label(),
                fallback.to.label(),
                fallback.describe()
            ),
            (None, Some(previous)) => format!(
                "Agents configured for {} run on it again instead of {}",
                previous.from.label(),
                previous.to.label()
            ),
            (None, None) => return None,
        };
        let why = fallback.map(|f| SwitchReason::UsageLimit.why(f.from));
        let error = self
            .backends
            .save(ctx.root)
            .err()
            .map(|err| format!("Could not save the backend fallback: {err}"));
        log(ctx, author, None, &what, why.as_deref()).or(error)
    }

    /// Move a session now if it is between turns or stopped, else after its turn.
    fn move_when_free(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        target: AgentBackend,
        reason: SwitchReason,
    ) -> Option<String> {
        let live = self.live.get_mut(card_id)?;
        if !live.running() {
            live.snooze_until = None;
            live.limit_hit = false;
            return self.request_start(ctx, card_id);
        }
        if !live.between_turns() {
            live.defer(Deferred::Backend { target, reason });
            return None;
        }
        self.move_session(ctx, card_id, target, &reason)
    }

    /// Move a running session that is between turns to `target`, with a handoff.
    fn move_session(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        target: AgentBackend,
        reason: &SwitchReason,
    ) -> Option<String> {
        let from = self.live.get(card_id)?.backend();
        if from == target {
            return None;
        }
        let handoff = self.handoff_text(ctx, card_id, from, reason);
        let live = self.live.get_mut(card_id)?;
        if let Err(err) = live.switch_backend(target, &handoff, ctx.wake()) {
            live.notice(&err, true);
            return Some(err);
        }
        self.record_move(ctx, card_id, from, target, reason)
    }

    /// Each tick: end an expired fallback, move agents that hit the limit while a
    /// fallback is on, and apply switches and restarts that waited for a turn to end.
    pub(super) fn settle_backends(&mut self, ctx: &AgentContext) -> Option<String> {
        let mut error = None;
        if self
            .backends
            .fallback
            .is_some_and(|fallback| fallback.expired(unix_now()))
        {
            error = self.end_fallback(ctx, SwitchReason::FallbackOver);
        }
        error = self.follow_fallback(ctx).or(error);
        self.apply_deferred(ctx).or(error)
    }

    /// Move agents that reached the limit while a fallback is on, between turns.
    fn follow_fallback(&mut self, ctx: &AgentContext) -> Option<String> {
        let fallback = self.active_fallback()?;
        let limited: Vec<String> = self
            .live
            .iter()
            .filter(|(_, live)| {
                live.limit_hit && live.backend() == fallback.from && live.between_turns()
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut error = None;
        for card_id in limited {
            let reason = SwitchReason::UsageLimit;
            error = self
                .move_session(ctx, &card_id, fallback.to, &reason)
                .or(error);
        }
        error
    }

    /// Apply switches and restarts that waited for a turn to end.
    fn apply_deferred(&mut self, ctx: &AgentContext) -> Option<String> {
        let ready: Vec<(String, Deferred)> = self
            .live
            .iter_mut()
            .filter(|(_, live)| live.between_turns())
            .filter_map(|(id, live)| live.deferred.take().map(|change| (id.clone(), change)))
            .collect();
        let mut error = None;
        for (card_id, change) in ready {
            match change {
                Deferred::Backend { target, reason } => {
                    error = self.move_session(ctx, &card_id, target, &reason).or(error);
                }
                Deferred::Restart => {
                    if let Some(live) = self.live.get_mut(&card_id) {
                        super::session_commands::restart_now(live, ctx);
                    }
                }
            }
        }
        error
    }

    /// The handoff for an agent moving away from `from`, from its trace so far.
    pub(super) fn handoff_text(
        &self,
        ctx: &AgentContext,
        card_id: &str,
        from: AgentBackend,
        reason: &SwitchReason,
    ) -> String {
        let step = ctx.step_of(card_id).map(|(_, step)| step);
        let trace = ctx
            .project
            .and_then(|project| project.trace(card_id).ok())
            .unwrap_or_default();
        handoff_message_with_trace(
            from,
            card_id,
            step.as_deref(),
            reason.limit_reached(),
            &trace,
        )
    }

    /// For a freshly started session: hand the work over when the agent last ran on
    /// another backend. Returns whether a handoff went out.
    pub(super) fn hand_over_if_moved(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        live: &mut LiveSession,
    ) -> bool {
        let now = live.backend();
        let previous = self.backends.last_used.get(card_id).copied();
        let moved_from = previous.filter(|previous| *previous != now);
        if let Some(from) = moved_from {
            let reason = SwitchReason::Configured;
            let handoff = self.handoff_text(ctx, card_id, from, &reason);
            live.send_automatic(&handoff, &format!("Handed off from {}.", from.label()));
            if let Some(err) = self.record_move(ctx, card_id, from, now, &reason) {
                live.notice(&err, true);
            }
        } else if previous.is_none()
            && let Some(err) = self.remember_backend(ctx, card_id, now)
        {
            live.notice(&err, true);
        }
        moved_from.is_some()
    }

    /// Remember the agent's new backend and log the move.
    pub(super) fn record_move(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        from: AgentBackend,
        to: AgentBackend,
        reason: &SwitchReason,
    ) -> Option<String> {
        let what = format!("Moved this agent from {} to {}", from.label(), to.label());
        let mut error = self.remember_backend(ctx, card_id, to);
        let why = reason.why(from);
        error = log(ctx, author_for(reason), Some(card_id), &what, Some(&why)).or(error);
        if let (Some(err), Some(live)) = (&error, self.live.get_mut(card_id)) {
            live.notice(err, true);
        }
        error
    }

    fn remember_backend(
        &mut self,
        ctx: &AgentContext,
        card_id: &str,
        backend: AgentBackend,
    ) -> Option<String> {
        self.backends.last_used.insert(card_id.to_string(), backend);
        self.backends
            .save(ctx.root)
            .err()
            .map(|err| format!("Could not save which backend this agent runs on: {err}"))
    }
}

/// The researcher made the change, or rlab did on its own.
fn author_for(reason: &SwitchReason) -> Author {
    match reason {
        SwitchReason::Researcher => Author::Researcher,
        SwitchReason::UsageLimit | SwitchReason::Configured | SwitchReason::FallbackOver => {
            Author::Rlab
        }
    }
}

/// Append a backend change to the decision log.
fn log(
    ctx: &AgentContext,
    author: Author,
    task: Option<&str>,
    what: &str,
    why: Option<&str>,
) -> Option<String> {
    let entry = Entry {
        author,
        task,
        what,
        why,
    };
    decisions::record(ctx.root, &entry)
        .err()
        .map(|err| format!("Could not write the decision log: {err}"))
}
