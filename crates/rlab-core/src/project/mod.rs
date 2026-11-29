//! A research project on disk: `<root>/.rlab/` holds cards, traces, checks, workflow
//! metadata and settings, while `<root>/research/` holds papers, experiments, datasets
//! and models.

pub mod card;
pub mod decisions;
pub mod flow;
pub mod layout;
pub mod package;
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
        let cards_dir = layout::cards_dir(root);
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

    /// Directory holding Assay's project metadata (`.rlab/`): cards, traces, checks,
    /// generated playbooks, and overrides.
    pub fn research_dir(&self) -> PathBuf {
        layout::meta_dir(&self.root)
    }

    pub fn trace_path(&self, card_id: &str) -> PathBuf {
        layout::traces_dir(&self.root).join(format!("{card_id}.jsonl"))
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
        let entry = entry.map_err(Error::io(&dir))?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "md") {
            paths.push(path);
        }
    }
    Ok(paths)
}
