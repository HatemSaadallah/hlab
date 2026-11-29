//! Every file change made while approving a plan or a revision, so that all of them can
//! be undone when one fails.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::project::trace::TraceEvent;
use crate::util::fs;

#[derive(Default)]
pub(crate) struct Transaction {
    created: Vec<PathBuf>,
    /// Files replaced or removed, with what they held before (`None`: did not exist).
    previous: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Transaction {
    pub(crate) fn create(&mut self, path: &Path, text: &str) -> Result<()> {
        if !fs::create_new(path, text)? {
            return Err(Error::Config(format!("{} already exists", path.display())));
        }
        self.created.push(path.to_path_buf());
        Ok(())
    }

    pub(crate) fn replace(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.remember(path)?;
        fs::write_atomic(path, bytes)
    }

    pub(crate) fn remove(&mut self, path: &Path) -> Result<()> {
        self.remember(path)?;
        fs::remove_if_present(path)
    }

    /// Add `text` to the end of `path`, creating it when missing.
    pub(crate) fn append(&mut self, path: &Path, text: &str) -> Result<()> {
        let mut bytes = fs::read_bytes_optional(path)?.unwrap_or_default();
        bytes.extend_from_slice(text.as_bytes());
        self.replace(path, &bytes)
    }

    /// Add trace events to a card's trace.
    pub(crate) fn append_events(&mut self, path: &Path, events: &[TraceEvent]) -> Result<()> {
        let mut text = String::new();
        for event in events {
            text.push_str(&trace_line(event)?);
        }
        self.append(path, &text)
    }

    fn remember(&mut self, path: &Path) -> Result<()> {
        let before = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        self.previous.push((path.to_path_buf(), before));
        Ok(())
    }

    /// Undo everything, newest first. Returns `cause`, or `RollbackFailed` listing what
    /// could not be undone.
    pub(crate) fn roll_back(self, cause: Error) -> Error {
        let mut leftovers = Vec::new();
        for (path, before) in self.previous.into_iter().rev() {
            let undone = match before {
                Some(bytes) => fs::write_atomic(&path, &bytes),
                None => fs::remove_if_present(&path),
            };
            if undone.is_err() {
                leftovers.push(path);
            }
        }
        for path in self.created.into_iter().rev() {
            if fs::remove_if_present(&path).is_err() {
                leftovers.push(path);
            }
        }
        if leftovers.is_empty() {
            cause
        } else {
            Error::RollbackFailed {
                cause: Box::new(cause),
                leftovers,
            }
        }
    }
}

pub(crate) fn trace_line(event: &TraceEvent) -> Result<String> {
    let mut line =
        serde_json::to_string(event).map_err(|source| Error::Trace { line: 0, source })?;
    line.push('\n');
    Ok(line)
}
