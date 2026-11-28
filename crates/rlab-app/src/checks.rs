//! Running the checker in the background and collecting its verdicts.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};

use rlab_core::checker::verdict::CheckRecord;

use crate::Waker;

pub type CheckOutcome = Result<CheckRecord, String>;

#[derive(Default)]
pub struct Checks {
    running: HashMap<String, Receiver<CheckOutcome>>,
    /// Cards already checked automatically since they entered review.
    auto_started: HashSet<String>,
    pub last_error: HashMap<String, String>,
}

impl Checks {
    pub fn is_running(&self, card_id: &str) -> bool {
        self.running.contains_key(card_id)
    }

    /// Cards whose check is running now.
    pub fn running_cards(&self) -> Vec<String> {
        let mut cards: Vec<String> = self.running.keys().cloned().collect();
        cards.sort();
        cards
    }

    pub fn running_count(&self) -> usize {
        self.running.len()
    }

    pub fn start(&mut self, root: &Path, card_id: &str, waker: &Waker) {
        if self.is_running(card_id) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let (root, card, waker) = (root.to_path_buf(), card_id.to_string(), waker.clone());
        std::thread::spawn(move || {
            let outcome =
                rlab_core::checker::run_check(&root, &card).map_err(|err| err.to_string());
            let _ = sender.send(outcome);
            waker();
        });
        self.last_error.remove(card_id);
        self.running.insert(card_id.to_string(), receiver);
    }

    /// Check every card that has just reached review, once.
    pub fn auto_start(&mut self, root: &Path, waiting: &[String], waker: &Waker) {
        self.auto_started.retain(|card| waiting.contains(card));
        for card_id in waiting {
            if self.auto_started.insert(card_id.clone()) {
                self.start(root, card_id, waker);
            }
        }
    }

    /// Checks that finished since the last call. Failures to run are remembered for display.
    pub fn finished(&mut self) -> Vec<(String, CheckRecord)> {
        let done: Vec<(String, CheckOutcome)> = self
            .running
            .iter()
            .filter_map(|(card, receiver)| {
                receiver
                    .try_recv()
                    .ok()
                    .map(|outcome| (card.clone(), outcome))
            })
            .collect();
        let mut records = Vec::new();
        for (card, outcome) in done {
            self.running.remove(&card);
            match outcome {
                Ok(record) => records.push((card, record)),
                Err(err) => {
                    self.last_error.insert(card, err);
                }
            }
        }
        records
    }
}
