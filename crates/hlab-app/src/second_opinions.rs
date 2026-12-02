//! Second analyses running in the background, one per card at a time. A finished one
//! leaves its record on disk and wakes the app, which shows it; one that could not run
//! keeps its reason until the next try.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use crate::Waker;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisState {
    Running,
    /// It could not run, and why.
    Failed(String),
}

#[derive(Default, Clone)]
pub struct SecondOpinions {
    states: Arc<Mutex<HashMap<String, AnalysisState>>>,
}

impl SecondOpinions {
    pub fn state(&self, card_id: &str) -> Option<AnalysisState> {
        self.states
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(card_id)
            .cloned()
    }

    /// Start a second analysis of the card by `analyst` (a configured checker, or the
    /// first one). Refused while one is already running for it.
    pub fn start(
        &self,
        root: &Path,
        card_id: &str,
        analyst: Option<String>,
        waker: &Waker,
    ) -> Result<(), String> {
        {
            let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
            if states.get(card_id) == Some(&AnalysisState::Running) {
                return Err("A second analysis of this substep is already running".to_string());
            }
            states.insert(card_id.to_string(), AnalysisState::Running);
        }
        let states = Arc::clone(&self.states);
        let (root, card, waker) = (root.to_path_buf(), card_id.to_string(), waker.clone());
        std::thread::spawn(move || {
            let homes = hlab_core::skills::SkillHomes::from_env();
            let outcome = hlab_core::checker::second_analyst::analyse(
                &root,
                &card,
                analyst.as_deref(),
                &homes,
            );
            let mut states = states.lock().unwrap_or_else(PoisonError::into_inner);
            match outcome {
                Ok(_) => {
                    states.remove(&card);
                }
                Err(error) => {
                    states.insert(card, AnalysisState::Failed(error.to_string()));
                }
            }
            drop(states);
            waker();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_analysis_that_cannot_run_keeps_its_reason() {
        let dir = tempfile::tempdir().unwrap();
        let opinions = SecondOpinions::default();
        let waker: Waker = Arc::new(|| {});
        opinions
            .start(dir.path(), "r0001-none", None, &waker)
            .unwrap();
        let started = std::time::Instant::now();
        while opinions.state("r0001-none") == Some(AnalysisState::Running)
            && started.elapsed().as_secs() < 10
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let Some(AnalysisState::Failed(reason)) = opinions.state("r0001-none") else {
            panic!("expected a failure");
        };
        assert!(reason.contains("no claims"), "{reason}");
    }
}
