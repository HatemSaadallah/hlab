//! Which skills each role gets, as `[skills]` in `.rlab/rlab.toml` records it:
//!
//! ```toml
//! [skills]
//! lead = ["superpowers/systematic-debugging"]
//! planner = ["superpowers/brainstorming", "superpowers/writing-plans"]
//! substeps = ["superpowers/test-driven-development", "project/project-rules"]
//! checker = []
//!
//! [skills.packs]
//! superpowers = "7.0.2"
//! ```
//!
//! `[skills.packs]` records the version of each pack the choice was made with, so the
//! project says which skills its agents worked with. A project without `[skills]` uses
//! the defaults; a role missing from the table uses its default.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use super::catalog::Catalog;
use super::defaults::default_selection;
use super::id::SkillId;
use crate::error::{Error, Result};
use crate::types::SkillRole;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selection {
    roles: BTreeMap<SkillRole, BTreeSet<SkillId>>,
}

impl Selection {
    pub fn role(&self, role: SkillRole) -> &BTreeSet<SkillId> {
        static EMPTY: BTreeSet<SkillId> = BTreeSet::new();
        self.roles.get(&role).unwrap_or(&EMPTY)
    }

    pub fn set(&mut self, role: SkillRole, skills: BTreeSet<SkillId>) {
        self.roles.insert(role, skills);
    }

    /// Every skill some role is given.
    pub fn all(&self) -> BTreeSet<&SkillId> {
        self.roles.values().flatten().collect()
    }
}

/// What the project's `[skills]` table says, before defaults fill the gaps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Saved {
    pub roles: BTreeMap<SkillRole, BTreeSet<SkillId>>,
    /// The version of each pack when the choice was saved.
    pub packs: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
struct File {
    skills: Option<Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    lead: Option<Vec<String>>,
    planner: Option<Vec<String>>,
    substeps: Option<Vec<String>>,
    checker: Option<Vec<String>>,
    #[serde(default)]
    packs: BTreeMap<String, String>,
}

impl Table {
    fn role(&self, role: SkillRole) -> Option<&Vec<String>> {
        match role {
            SkillRole::Lead => self.lead.as_ref(),
            SkillRole::Planner => self.planner.as_ref(),
            SkillRole::Substeps => self.substeps.as_ref(),
            SkillRole::Checker => self.checker.as_ref(),
        }
    }
}

/// The project's `[skills]` table, or `None` when it has none. A table Assay cannot
/// read is an error: guessing would give agents skills the researcher did not choose.
pub fn load_saved(root: &Path) -> Result<Option<Saved>> {
    let path = crate::project::layout::config_path(root);
    let Some(file) = crate::util::fs::read_toml::<File>(&path)? else {
        return Ok(None);
    };
    let Some(table) = file.skills else {
        return Ok(None);
    };
    let mut saved = Saved {
        packs: table.packs.clone(),
        ..Saved::default()
    };
    for role in SkillRole::ALL {
        let Some(ids) = table.role(role) else {
            continue;
        };
        let parsed = ids
            .iter()
            .map(|text| text.parse::<SkillId>())
            .collect::<std::result::Result<BTreeSet<_>, _>>()
            .map_err(|err| Error::Config(format!("[skills] {}: {err}", role.as_str())))?;
        saved.roles.insert(role, parsed);
    }
    Ok(Some(saved))
}

/// What each role gets: the saved choice, with defaults for roles it does not name.
pub fn effective(saved: Option<&Saved>, catalog: &Catalog) -> Selection {
    let mut selection = default_selection(catalog);
    if let Some(saved) = saved {
        for (role, skills) in &saved.roles {
            selection.set(*role, skills.clone());
        }
    }
    selection
}

/// Load the project's choice and fill it in with defaults.
pub fn load(root: &Path, catalog: &Catalog) -> Result<Selection> {
    Ok(effective(load_saved(root)?.as_ref(), catalog))
}

/// Write `[skills]` for every role, recording the installed version of each pack a
/// chosen skill comes from. Other tables and comments are kept.
pub fn save(root: &Path, selection: &Selection, catalog: &Catalog) -> Result<()> {
    let mut packs = BTreeMap::new();
    for id in selection.all() {
        if let Some(version) = catalog.pack(&id.pack).and_then(|pack| pack.version.clone()) {
            packs.insert(id.pack.clone(), version);
        }
    }
    crate::project::settings::edit_table(root, "skills", |item| {
        let Some(table) = item.as_table_mut() else {
            return;
        };
        for role in SkillRole::ALL {
            table[role.as_str()] = toml_edit::value(id_array(selection.role(role)));
        }
        table.remove("packs");
        if !packs.is_empty() {
            let mut versions = toml_edit::Table::new();
            for (pack, version) in &packs {
                versions[pack.as_str()] = toml_edit::value(version.as_str());
            }
            table.insert("packs", toml_edit::Item::Table(versions));
        }
    })
}

/// One id per line, so a diff of the config shows which skill changed.
fn id_array(ids: &BTreeSet<SkillId>) -> toml_edit::Array {
    let mut array: toml_edit::Array = ids.iter().map(ToString::to_string).collect();
    if !array.is_empty() {
        for value in array.iter_mut() {
            value.decor_mut().set_prefix("\n    ");
        }
        array.set_trailing_comma(true);
        array.set_trailing("\n");
    }
    array
}

#[cfg(test)]
mod tests;
