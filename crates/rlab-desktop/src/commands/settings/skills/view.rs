//! What the Skills tab shows: every pack of skills on this computer with a switch per
//! role, the project's choice (or the defaults), and what each backend can honour.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rlab_core::checker::config::ProjectChecks;
use rlab_core::skills::{
    self, Catalog, Pack, PackSource, SUPERPOWERS_PACK, Saved, Selection, SkillHomes, SkillId,
};
use rlab_core::types::{CheckerBackend, SkillRole};
use serde::{Deserialize, Serialize};

/// A role as the tab shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum RoleId {
    Lead,
    Planner,
    Substeps,
    Checker,
}

impl From<SkillRole> for RoleId {
    fn from(role: SkillRole) -> Self {
        match role {
            SkillRole::Lead => RoleId::Lead,
            SkillRole::Planner => RoleId::Planner,
            SkillRole::Substeps => RoleId::Substeps,
            SkillRole::Checker => RoleId::Checker,
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleView {
    pub id: RoleId,
    /// The column heading.
    pub label: String,
    pub detail: String,
}

/// Which skills each role gets; skill ids like `superpowers/brainstorming`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SkillsForm {
    pub lead: Vec<String>,
    pub planner: Vec<String>,
    pub substeps: Vec<String>,
    pub checker: Vec<String>,
}

impl SkillsForm {
    pub fn from_selection(selection: &Selection) -> SkillsForm {
        let ids = |role| {
            selection
                .role(role)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        SkillsForm {
            lead: ids(SkillRole::Lead),
            planner: ids(SkillRole::Planner),
            substeps: ids(SkillRole::Substeps),
            checker: ids(SkillRole::Checker),
        }
    }

    pub fn to_selection(&self) -> Result<Selection, String> {
        let mut selection = Selection::default();
        for role in SkillRole::ALL {
            let list = match role {
                SkillRole::Lead => &self.lead,
                SkillRole::Planner => &self.planner,
                SkillRole::Substeps => &self.substeps,
                SkillRole::Checker => &self.checker,
            };
            let ids = list
                .iter()
                .map(|text| text.parse::<SkillId>())
                .collect::<Result<BTreeSet<_>, _>>()
                .map_err(|err| format!("Not saved: {err}."))?;
            selection.set(role, ids);
        }
        Ok(selection)
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SkillRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub installed: bool,
    /// Why it is off by default: it conflicts with how Assay works.
    pub why_off: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SkillPack {
    pub id: String,
    pub title: String,
    /// Where the pack comes from, e.g. "Claude Code plugin".
    pub source: String,
    pub version: Option<String>,
    /// The version the project's choice was saved with, when it differs.
    pub saved_version: Option<String>,
    pub installed: bool,
    pub skills: Vec<SkillRow>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BackendNote {
    pub backend: String,
    pub text: String,
    /// The backend cannot give every role exactly the skills chosen here.
    pub limited: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SkillsView {
    pub roles: Vec<RoleView>,
    pub packs: Vec<SkillPack>,
    pub form: SkillsForm,
    /// The project has no `[skills]` table yet: the form shows the defaults.
    pub using_defaults: bool,
    /// Why saving is refused: the saved choice cannot be read.
    pub locked: Option<String>,
    pub superpowers_installed: bool,
    pub backends: Vec<BackendNote>,
    /// Packs or skills that could not be read.
    pub problems: Vec<String>,
}

fn roles() -> Vec<RoleView> {
    SkillRole::ALL
        .into_iter()
        .map(|role| {
            let (label, detail) = match role {
                SkillRole::Lead => ("Lead", "The project chat's agent."),
                SkillRole::Planner => ("Planner", "Drafts and revises the workflow."),
                SkillRole::Substeps => ("Substeps", "The agents doing each substep."),
                SkillRole::Checker => ("Checker", "Reviews each substep independently."),
            };
            RoleView {
                id: role.into(),
                label: label.to_string(),
                detail: detail.to_string(),
            }
        })
        .collect()
}

pub fn skills_view(root: &Path, homes: &SkillHomes) -> SkillsView {
    let catalog = Catalog::discover(homes, root);
    let (saved, locked) = match skills::load_saved(root) {
        Ok(saved) => (saved, None),
        Err(error) => (
            None,
            Some(format!("Cannot read the skills settings: {error}")),
        ),
    };
    let selection = skills::effective(saved.as_ref(), &catalog);
    SkillsView {
        roles: roles(),
        packs: packs(&catalog, saved.as_ref(), &selection),
        form: SkillsForm::from_selection(&selection),
        using_defaults: saved.is_none() && locked.is_none(),
        locked,
        superpowers_installed: catalog.pack(SUPERPOWERS_PACK).is_some(),
        backends: backend_notes(root, homes),
        problems: catalog.problems.clone(),
    }
}

fn packs(catalog: &Catalog, saved: Option<&Saved>, selection: &Selection) -> Vec<SkillPack> {
    let saved_versions = saved.map(|saved| saved.packs.clone()).unwrap_or_default();
    let mut packs: Vec<SkillPack> = catalog
        .packs
        .iter()
        .map(|pack| installed_pack(pack, saved_versions.get(&pack.id)))
        .collect();
    // Chosen skills that are not installed stay visible, so the choice is not lost.
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in selection.all() {
        if catalog.find(id).is_none() {
            missing
                .entry(id.pack.clone())
                .or_default()
                .push(id.name.clone());
        }
    }
    if catalog.pack(SUPERPOWERS_PACK).is_none() {
        missing.entry(SUPERPOWERS_PACK.to_string()).or_default();
    }
    for (pack_id, names) in missing {
        let rows = names.iter().map(|name| missing_row(&pack_id, name));
        match packs.iter_mut().find(|pack| pack.id == pack_id) {
            Some(pack) => pack.skills.extend(rows),
            None => {
                let pack = missing_pack(&pack_id, saved_versions.get(&pack_id), rows.collect());
                let at = usize::from(pack_id != SUPERPOWERS_PACK) * packs.len();
                packs.insert(at, pack);
            }
        }
    }
    packs
}

fn installed_pack(pack: &Pack, saved_version: Option<&String>) -> SkillPack {
    let (title, source) = match &pack.source {
        PackSource::Plugin { .. } => (title_of(&pack.id), "Claude Code plugin"),
        PackSource::Personal => ("Personal".to_string(), "Your skills in ~/.claude/skills"),
        PackSource::Project => ("This project".to_string(), "This project's .claude/skills"),
    };
    let skills = pack
        .skills
        .iter()
        .map(|skill| {
            let id = SkillId::new(&pack.id, &skill.name);
            SkillRow {
                id: id.to_string(),
                name: skill.name.clone(),
                description: skill.description.clone(),
                installed: true,
                why_off: skills::why_off(&id).map(str::to_string),
            }
        })
        .collect();
    SkillPack {
        id: pack.id.clone(),
        title,
        source: source.to_string(),
        version: pack.version.clone(),
        saved_version: saved_version
            .filter(|v| Some(*v) != pack.version.as_ref())
            .cloned(),
        installed: true,
        skills,
    }
}

fn missing_pack(id: &str, saved_version: Option<&String>, skills: Vec<SkillRow>) -> SkillPack {
    SkillPack {
        id: id.to_string(),
        title: title_of(id),
        source: "Not installed on this computer".to_string(),
        version: None,
        saved_version: saved_version.cloned(),
        installed: false,
        skills,
    }
}

fn missing_row(pack: &str, name: &str) -> SkillRow {
    let id = SkillId::new(pack, name);
    SkillRow {
        id: id.to_string(),
        name: name.to_string(),
        description: String::new(),
        installed: false,
        why_off: skills::why_off(&id).map(str::to_string),
    }
}

/// `superpowers` → "Superpowers", `agy-delegate` → "Agy delegate".
fn title_of(id: &str) -> String {
    let spaced = id.replace(['-', '_'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What each backend does with the choice, and where it cannot follow it.
fn backend_notes(root: &Path, homes: &SkillHomes) -> Vec<BackendNote> {
    let note = |backend: &str, text: String, limited: bool| BackendNote {
        backend: backend.to_string(),
        text,
        limited,
    };
    let mut notes = vec![
        note(
            "Claude Code",
            "Gets exactly these skills. In Assay's sessions your installed plugins with skills are switched off and the personal and project skills you did not choose are hidden; your own Claude settings are not changed.".into(),
            false,
        ),
        note(
            "Codex",
            "Gets the chosen skills in each session, next to Codex's own built-in skills.".into(),
            false,
        ),
    ];
    let agy = skills::agy_user_skills(homes);
    let agy_text = if agy.is_empty() {
        "Gets the chosen skills in each session.".to_string()
    } else {
        let count = match agy.len() {
            1 => "the skill".to_string(),
            n => format!("the {n} skills"),
        };
        format!(
            "Gets the chosen skills, but also always loads {count} installed for all of Antigravity on this computer ({}). AGY cannot hide them for one role.",
            names_preview(&agy)
        )
    };
    notes.push(note("AGY", agy_text, !agy.is_empty()));
    if codex_checks(root) {
        notes.push(note(
            "Codex checker",
            "Runs without skills: `codex exec` cannot load a skill folder for one run, so the Checker column only applies when Claude Code or AGY checks.".into(),
            true,
        ));
    }
    notes
}

/// The first few names, then how many more: a note stays one or two lines.
fn names_preview(names: &[String]) -> String {
    const SHOWN: usize = 3;
    if names.len() <= SHOWN + 1 {
        return names.join(", ");
    }
    format!(
        "{} and {} more",
        names[..SHOWN].join(", "),
        names.len() - SHOWN
    )
}

/// Whether a Codex checker is among the project's selected checkers. An unreadable
/// checker setting adds no note here: the Core checker tab already says what is wrong.
fn codex_checks(root: &Path) -> bool {
    ProjectChecks::load(root)
        .and_then(|checks| checks.selected())
        .map(|selected| {
            selected
                .iter()
                .any(|(_, config)| config.backend == CheckerBackend::Codex)
        })
        .unwrap_or(false)
}
