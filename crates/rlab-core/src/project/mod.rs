//! A research project on disk: `<root>/research/` holds cards, traces and overrides,
//! and the pieces that describe it: cards, playbooks, traces, flows, settings and rules.

pub mod card;
pub mod flow;
pub mod plan;
pub mod playbook;
pub mod rules;
pub mod scaffold;
pub mod settings;
pub mod trace;

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::card::Card;
use crate::project::playbook::Playbook;
use trace::TraceEvent;

pub const RESEARCH_DIR: &str = "research";

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub cards: Vec<Card>,
}

impl Project {
    pub fn load(root: &Path) -> Result<Project> {
        let cards_dir = root.join(RESEARCH_DIR).join("cards");
        let mut cards = Vec::new();
        for path in markdown_files(&cards_dir)? {
            cards.push(Card::load(&path)?);
        }
        cards.sort_by(|a, b| a.meta.id.cmp(&b.meta.id));
        Ok(Project {
            root: root.to_path_buf(),
            cards,
        })
    }

    pub fn research_dir(&self) -> PathBuf {
        self.root.join(RESEARCH_DIR)
    }

    pub fn trace_path(&self, card_id: &str) -> PathBuf {
        self.research_dir()
            .join("traces")
            .join(format!("{card_id}.jsonl"))
    }

    pub fn trace(&self, card_id: &str) -> Result<Vec<TraceEvent>> {
        trace::read(&self.trace_path(card_id))
    }

    pub fn playbook(&self, card: &Card) -> Result<Playbook> {
        Playbook::for_project(&self.research_dir(), &card.meta.playbook)
    }

    pub fn card(&self, card_id: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.meta.id == card_id)
    }
}

fn markdown_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Io {
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "md") {
            paths.push(path);
        }
    }
    Ok(paths)
}
