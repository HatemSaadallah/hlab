//! The skills each role gets before the researcher chooses (a project with no `[skills]`
//! table), and why some superpowers skills stay off: they fight how Assay works.

use std::collections::BTreeSet;

use super::catalog::{Catalog, PackSource};
use super::id::{SUPERPOWERS_PACK, SkillId};
use super::selection::Selection;
use crate::types::SkillRole;

/// Superpowers skills on by default, per role. The checker gets none: it must stay an
/// independent reviewer.
fn superpowers_defaults(role: SkillRole) -> &'static [&'static str] {
    match role {
        SkillRole::Substeps => &[
            "test-driven-development",
            "systematic-debugging",
            "verification-before-completion",
            "receiving-code-review",
        ],
        SkillRole::Planner => &["brainstorming", "writing-plans"],
        SkillRole::Lead => &["systematic-debugging", "verification-before-completion"],
        SkillRole::Checker => &[],
    }
}

/// Why a skill is off by default because it conflicts with Assay, if it does.
pub fn why_off(id: &SkillId) -> Option<&'static str> {
    if id.pack != SUPERPOWERS_PACK {
        return None;
    }
    let reason = match id.name.as_str() {
        "using-git-worktrees" => "Assay gives each substep its place to work and commits for it.",
        "finishing-a-development-branch" => {
            "It offers merges and pull requests; Assay commits each passed substep and merges nothing."
        }
        "subagent-driven-development" => {
            "Assay already splits the work into substeps, each with its own agent and check."
        }
        "dispatching-parallel-agents" => "rlab runs independent substeps side by side itself.",
        "executing-plans" => "Assay carries out the approved workflow substep by substep.",
        "using-superpowers" => {
            "It tells agents to invoke skills before any reply, which fights Assay's own flow."
        }
        "requesting-code-review" => "Assay has its own independent checker for every substep.",
        _ => return None,
    };
    Some(reason)
}

/// The defaults for the skills installed now. Skills that are not installed are simply
/// not chosen. The researcher's own and the project's skills (such as Assay's generated
/// `project-rules`) stay on for every role but the checker, as agents saw them before.
pub fn default_selection(catalog: &Catalog) -> Selection {
    let mut selection = Selection::default();
    for role in SkillRole::ALL {
        let mut chosen = BTreeSet::new();
        if let Some(pack) = catalog.pack(SUPERPOWERS_PACK) {
            for name in superpowers_defaults(role) {
                if pack.skill(name).is_some() {
                    chosen.insert(SkillId::new(SUPERPOWERS_PACK, name));
                }
            }
        }
        if role != SkillRole::Checker {
            for pack in &catalog.packs {
                if matches!(pack.source, PackSource::Personal | PackSource::Project) {
                    chosen.extend(pack.skills.iter().map(|s| SkillId::new(&pack.id, &s.name)));
                }
            }
        }
        selection.set(role, chosen);
    }
    selection
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::testing::Fake;

    fn names(selection: &Selection, role: SkillRole) -> Vec<String> {
        selection
            .role(role)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn defaults_follow_the_researchers_choice_per_role() {
        let fake = Fake::with_superpowers();
        let catalog = Catalog::discover(&fake.homes, &fake.project());
        let defaults = default_selection(&catalog);
        assert_eq!(
            names(&defaults, SkillRole::Substeps),
            [
                "superpowers/receiving-code-review",
                "superpowers/systematic-debugging",
                "superpowers/test-driven-development",
                "superpowers/verification-before-completion",
            ]
        );
        assert_eq!(
            names(&defaults, SkillRole::Planner),
            ["superpowers/brainstorming", "superpowers/writing-plans"]
        );
        assert_eq!(
            names(&defaults, SkillRole::Lead),
            [
                "superpowers/systematic-debugging",
                "superpowers/verification-before-completion"
            ]
        );
        assert!(defaults.role(SkillRole::Checker).is_empty());
    }

    #[test]
    fn without_superpowers_no_superpowers_defaults_are_chosen() {
        let fake = Fake::new();
        fake.add_project("project-rules", "Rules");
        let catalog = Catalog::discover(&fake.homes, &fake.project());
        let defaults = default_selection(&catalog);
        assert_eq!(
            names(&defaults, SkillRole::Substeps),
            ["project/project-rules"]
        );
        assert!(defaults.role(SkillRole::Checker).is_empty());
    }

    #[test]
    fn conflicting_skills_say_why_they_are_off() {
        let off = SkillId::new("superpowers", "using-superpowers");
        assert!(why_off(&off).unwrap().contains("Assay's own flow"));
        assert!(why_off(&SkillId::new("superpowers", "brainstorming")).is_none());
        assert!(why_off(&SkillId::new("personal", "using-git-worktrees")).is_none());
    }
}
