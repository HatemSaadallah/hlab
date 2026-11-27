//! Running the checker from the studio, in the background, and reacting to its verdict.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};

use rlab_core::checker::verdict::CheckRecord;
use rlab_core::project::card::Status;

use crate::state::Studio;

/// After this many failed checks the agent is not sent back automatically; the
/// researcher decides what happens next.
const MAX_AUTO_ROUNDS: u32 = 3;

#[derive(Default)]
pub struct Checks {
    running: HashMap<String, Receiver<Result<CheckRecord, String>>>,
    /// Cards already checked automatically since they entered review.
    auto_started: HashSet<String>,
    pub last_error: HashMap<String, String>,
}

impl Checks {
    pub fn is_running(&self, card_id: &str) -> bool {
        self.running.contains_key(card_id)
    }

    pub fn running_count(&self) -> usize {
        self.running.len()
    }

    pub fn start(&mut self, root: &std::path::Path, card_id: &str, ctx: &egui::Context) {
        if self.is_running(card_id) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let root = root.to_path_buf();
        let card = card_id.to_string();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome =
                rlab_core::checker::run_check(&root, &card).map_err(|err| err.to_string());
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
        self.last_error.remove(card_id);
        self.running.insert(card_id.to_string(), receiver);
    }
}

/// Start checks for cards that just reached review, and handle finished checks.
/// Returns true when a card changed.
pub fn update(studio: &mut Studio, ctx: &egui::Context) -> bool {
    auto_start(studio, ctx);
    let finished: Vec<(String, Result<CheckRecord, String>)> = studio
        .checks
        .running
        .iter()
        .filter_map(|(card, receiver)| {
            receiver
                .try_recv()
                .ok()
                .map(|outcome| (card.clone(), outcome))
        })
        .collect();
    let changed = !finished.is_empty();
    for (card_id, outcome) in finished {
        studio.checks.running.remove(&card_id);
        match outcome {
            Ok(record) => tell_agent(studio, &card_id, &record),
            Err(err) => {
                studio.checks.last_error.insert(card_id, err);
            }
        }
    }
    changed
}

fn auto_start(studio: &mut Studio, ctx: &egui::Context) {
    let Some(project) = &studio.project else {
        return;
    };
    let waiting: Vec<String> = project
        .cards
        .iter()
        .filter(|card| card.meta.status == Status::Check)
        .map(|card| card.meta.id.clone())
        .collect();
    studio
        .checks
        .auto_started
        .retain(|card| waiting.contains(card));
    for card_id in waiting {
        if studio.checks.auto_started.insert(card_id.clone()) {
            studio.checks.start(&studio.root, &card_id, ctx);
        }
    }
}

fn tell_agent(studio: &mut Studio, card_id: &str, record: &CheckRecord) {
    let Some(live) = studio.live.get_mut(card_id) else {
        return;
    };
    let report = format!("research/checks/{card_id}/{:03}.md", record.number);
    if record.passed {
        live.notice(
            &format!("Checker passed the card ({report}). It is done."),
            false,
        );
        return;
    }
    if !live.running() || record.number > MAX_AUTO_ROUNDS {
        live.notice(
            &format!("Checker failed the card ({report}). Decide how to proceed."),
            true,
        );
        return;
    }
    live.send(&format!(
        "The checker failed this card (verdict {:03}). Read {report}, fix every blocker and major \
         finding, then complete the `lint` step again so it goes back for review.",
        record.number
    ));
}
