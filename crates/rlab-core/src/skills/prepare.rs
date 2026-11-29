//! Giving one role its skills: a folder per role in `.rlab/state/skills/<role>/` that
//! every backend reads the same skills from.
//!
//! ```text
//! .rlab/state/skills/substeps/
//!   .claude-plugin/plugin.json   Claude Code loads the folder as a plugin (--plugin-dir)
//!   .agents/skills/<name>/       copies of the chosen skill folders
//!   rlab-skills.json             what was copied, so an unchanged folder is kept
//! ```
//!
//! Codex reads `.agents/skills` as an extra skill root (`skills/extraRoots/set`) and AGY
//! as an extra workspace folder (`additionalDirectories`). Skills are copied, not linked:
//! AGY skips linked skill folders.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::catalog::{Catalog, PackSource, SkillHomes};
use super::id::SkillId;
use super::selection;
use crate::error::{Error, Result};
use crate::types::SkillRole;

/// The plugin name Claude Code lists the skills under (`rlab:test-driven-development`).
pub const PLUGIN_NAME: &str = "rlab";
const MANIFEST: &str = "rlab-skills.json";

/// What a session needs to give its agent the role's skills.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionSkills {
    /// The role's folder; `None` when the role has no skills.
    pub dir: Option<PathBuf>,
    /// The skills in it, by folder name.
    pub names: Vec<String>,
    /// Chosen skills that are not installed, so not given.
    pub missing: Vec<SkillId>,
    /// Installed Claude Code plugins with skills (`name@marketplace`). Assay's Claude
    /// sessions switch them off, so agents see only the skills chosen here.
    pub claude_plugins_off: Vec<String>,
    /// Personal and project skill names Claude Code would load on its own; hidden, as
    /// the role's folder carries the chosen ones.
    pub claude_skills_hidden: Vec<String>,
}

impl SessionSkills {
    /// The folder Claude Code loads as a plugin.
    pub fn plugin_dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The folder holding one folder per skill (Codex's extra skill root).
    pub fn skills_root(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(".agents/skills"))
    }
}

pub fn role_dir(root: &Path, role: SkillRole) -> PathBuf {
    crate::project::layout::state_dir(root)
        .join("skills")
        .join(role.as_str())
}

/// Build the role's folder from the project's choice and say how to pass it on.
pub fn prepare(root: &Path, role: SkillRole, homes: &SkillHomes) -> Result<SessionSkills> {
    let catalog = Catalog::discover(homes, root);
    let selection = selection::load(root, &catalog)?;
    prepare_from(root, role, &catalog, selection.role(role))
}

pub fn prepare_from(
    root: &Path,
    role: SkillRole,
    catalog: &Catalog,
    chosen: &BTreeSet<SkillId>,
) -> Result<SessionSkills> {
    let mut skills = SessionSkills {
        claude_plugins_off: plugins_off(catalog),
        claude_skills_hidden: hidden_names(catalog),
        ..SessionSkills::default()
    };
    let mut copies = Vec::new();
    for id in chosen {
        let Some((_, skill)) = catalog.find(id) else {
            skills.missing.push(id.clone());
            continue;
        };
        let folder = if skills.names.contains(&skill.name) {
            format!("{}-{}", id.pack, skill.name)
        } else {
            skill.name.clone()
        };
        skills.names.push(folder.clone());
        copies.push(Copy {
            id: id.to_string(),
            folder,
            source: skill.dir.clone(),
            stamp: stamp(&skill.dir.join("SKILL.md")),
        });
    }
    let dir = role_dir(root, role);
    if copies.is_empty() {
        remove_dir(&dir)?;
        return Ok(skills);
    }
    if read_manifest(&dir).as_ref() != Some(&copies) {
        build(&dir, role, &copies)?;
    }
    skills.dir = Some(dir);
    Ok(skills)
}

fn plugins_off(catalog: &Catalog) -> Vec<String> {
    catalog
        .packs
        .iter()
        .filter_map(|pack| match &pack.source {
            PackSource::Plugin { key } => Some(key.clone()),
            PackSource::Personal | PackSource::Project => None,
        })
        .collect()
}

fn hidden_names(catalog: &Catalog) -> Vec<String> {
    let mut names = BTreeSet::new();
    for pack in &catalog.packs {
        if matches!(pack.source, PackSource::Personal | PackSource::Project) {
            for skill in &pack.skills {
                names.insert(skill.name.clone());
                names.insert(skill.declared_name.clone());
            }
        }
    }
    names.into_iter().collect()
}

/// One skill folder to copy, and how its source looked, to tell when it changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Copy {
    id: String,
    folder: String,
    source: PathBuf,
    stamp: Option<(u64, u64)>,
}

/// The size and modification time of a file, if it can be read.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((meta.len(), since.as_nanos() as u64))
}

fn read_manifest(dir: &Path) -> Option<Vec<Copy>> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write the folder next to the old one, then swap it in, so a session starting at the
/// same time never sees it half written.
fn build(dir: &Path, role: SkillRole, copies: &[Copy]) -> Result<()> {
    let parent = dir.parent().expect("a role folder has a parent");
    crate::util::fs::create_dir_all(parent)?;
    let unique = uuid::Uuid::new_v4().simple().to_string();
    let fresh = parent.join(format!(".{}-{unique}", role.as_str()));
    crate::util::fs::create_dir_all(&fresh.join(".agents/skills"))?;
    for copy in copies {
        let target = fresh.join(".agents/skills").join(&copy.folder);
        copy_dir(&copy.source, &target, 0)?;
    }
    let manifest = json!({
        "name": PLUGIN_NAME,
        "version": "1.0.0",
        "description": format!("The skills Assay gives the {} in this project.", role.label()),
        "skills": ["./.agents/skills/"],
    });
    crate::util::fs::write_json(&fresh.join(".claude-plugin/plugin.json"), &manifest)?;
    crate::util::fs::write_json(&fresh.join(MANIFEST), &copies)?;
    let old = parent.join(format!(".{}-old-{unique}", role.as_str()));
    if dir.exists() {
        std::fs::rename(dir, &old).map_err(Error::io(dir))?;
    }
    std::fs::rename(&fresh, dir).map_err(Error::io(dir))?;
    remove_dir(&old)
}

fn remove_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Io {
            path: dir.to_path_buf(),
            source,
        }),
    }
}

/// Skill folders are small; deeper nesting than this is a link loop, not a skill.
const MAX_DEPTH: usize = 12;

fn copy_dir(source: &Path, target: &Path, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::Config(format!(
            "{} is nested too deeply to be a skill",
            source.display()
        )));
    }
    crate::util::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source).map_err(Error::io(source))? {
        let entry = entry.map_err(Error::io(source))?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        // Follows links, so a skill that links its files in is copied whole.
        let meta = std::fs::metadata(&from).map_err(Error::io(&from))?;
        if meta.is_dir() {
            copy_dir(&from, &to, depth + 1)?;
        } else if meta.is_file() {
            std::fs::copy(&from, &to).map_err(Error::io(&from))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
