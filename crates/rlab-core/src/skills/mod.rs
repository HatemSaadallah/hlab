//! Agent skills (folders with a `SKILL.md`, the Agent Skills format) that Assay gives
//! each kind of agent in a project: the lead, the planner, the substep agents and the
//! checker. The researcher picks them per role; `.rlab/rlab.toml` records the choice
//! (`[skills]`), and each session gets its role's skills from one folder in
//! `.rlab/state/skills/<role>/`, so Claude Code, Codex and AGY agents of the same role
//! see the same skills.

mod catalog;
mod claude;
mod defaults;
mod frontmatter;
mod id;
mod prepare;
mod selection;
#[cfg(test)]
pub(crate) mod testing;

pub use catalog::{Catalog, Pack, PackSource, Skill, SkillHomes, agy_user_skills};
pub use defaults::{default_selection, why_off};
pub use id::{PERSONAL_PACK, PROJECT_PACK, SUPERPOWERS_PACK, SkillId};
pub use prepare::{PLUGIN_NAME, SessionSkills, prepare, prepare_from, role_dir};
pub use selection::{Saved, Selection, effective, load, load_saved, save};

/// The Claude Code plugin id that installs superpowers.
pub const SUPERPOWERS_PLUGIN: &str = "superpowers@claude-plugins-official";
